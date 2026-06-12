use std::{
    fs::{self, File},
    io::{self, Cursor, Read, Write},
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, anyhow, bail};
use plist::{Dictionary, Value};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

use crate::models::{Account, App};

pub fn resolve_output_path(app: &App, version: &str, output: Option<&Path>) -> Result<PathBuf> {
    let filename = format!(
        "{}_{}_{}.ipa",
        if app.bundle_id.is_empty() {
            "app"
        } else {
            &app.bundle_id
        },
        app.id,
        version
    );
    match output {
        None => Ok(std::env::current_dir()?.join(filename)),
        Some(path) if path.is_dir() => Ok(path.join(filename)),
        Some(path) => Ok(path.to_owned()),
    }
}

pub fn patch_ipa(src: &Path, dst: &Path, metadata: &Dictionary, account: &Account) -> Result<()> {
    let input = File::open(src).with_context(|| format!("打开临时 IPA 失败：{}", src.display()))?;
    let mut reader = ZipArchive::new(input).context("临时 IPA 不是有效 zip")?;
    let output =
        File::create(dst).with_context(|| format!("创建输出 IPA 失败：{}", dst.display()))?;
    let mut writer = ZipWriter::new(output);

    copy_zip(&mut reader, &mut writer)?;

    // IPA 必须包含 iTunesMetadata.plist，部分安装工具会读取这里的 Apple ID 信息。
    let mut patched = metadata.clone();
    patched.insert("apple-id".to_owned(), Value::String(account.email.clone()));
    patched.insert("userName".to_owned(), Value::String(account.email.clone()));
    writer.start_file("iTunesMetadata.plist", SimpleFileOptions::default())?;
    Value::Dictionary(patched).to_writer_binary(&mut writer)?;
    writer.finish()?;
    Ok(())
}

pub fn replicate_sinf(path: &Path, sinfs: &[Value]) -> Result<()> {
    if sinfs.is_empty() {
        return Ok(());
    }

    let input = File::open(path).with_context(|| format!("打开 IPA 失败：{}", path.display()))?;
    let mut reader = ZipArchive::new(input).context("IPA 不是有效 zip")?;
    let bundle_name = read_bundle_name(&mut reader)?;
    let manifest_paths = read_sinf_paths_from_manifest(&mut reader)?;
    let executable = if manifest_paths.is_none() {
        Some(read_bundle_executable(&mut reader)?)
    } else {
        None
    };

    let tmp_path = path.with_extension("ipa.sinf.tmp");
    let output = File::create(&tmp_path)
        .with_context(|| format!("创建临时 IPA 失败：{}", tmp_path.display()))?;
    let mut writer = ZipWriter::new(output);
    copy_zip(&mut reader, &mut writer)?;

    let sinf_data = parse_sinf_data(sinfs)?;
    let paths = manifest_paths.unwrap_or_else(|| {
        vec![format!(
            "SC_Info/{}.sinf",
            executable.unwrap_or_else(|| bundle_name.clone())
        )]
    });

    // 将 Apple 返回的授权 sinf 写入主 App 的 SC_Info 目录，保持 ipatool 的 IPA 修补行为。
    for (data, relative_path) in sinf_data.iter().zip(paths.iter()) {
        let entry = format!("Payload/{bundle_name}.app/{relative_path}");
        writer.start_file(entry, SimpleFileOptions::default())?;
        writer.write_all(data)?;
    }

    writer.finish()?;
    drop(reader);
    fs::rename(&tmp_path, path).with_context(|| {
        format!(
            "替换 IPA 失败：{} -> {}",
            tmp_path.display(),
            path.display()
        )
    })?;
    Ok(())
}

pub fn validate_appletv_package(path: &Path) -> Result<()> {
    let file = File::open(path)?;
    let mut archive = ZipArchive::new(file)?;
    for i in 0..archive.len() {
        let mut file = archive.by_index(i)?;
        if !file.name().starts_with("Payload/")
            || !file.name().ends_with(".app/Info.plist")
            || file.is_dir()
        {
            continue;
        }
        let mut data = Vec::new();
        file.read_to_end(&mut data)?;
        let plist = Value::from_reader(Cursor::new(data.as_slice()))?;
        let platforms = plist
            .as_dictionary()
            .and_then(|dict| dict.get("CFBundleSupportedPlatforms"))
            .and_then(Value::as_array);
        if platforms
            .into_iter()
            .flatten()
            .any(|v| v.as_string() == Some("AppleTVOS"))
        {
            return Ok(());
        }
    }
    bail!("下载的 IPA 没有声明 AppleTVOS 支持")
}

fn copy_zip(input: &mut ZipArchive<File>, output: &mut ZipWriter<File>) -> Result<()> {
    for i in 0..input.len() {
        let mut file = input.by_index(i)?;
        let options = SimpleFileOptions::default()
            .compression_method(file.compression())
            .last_modified_time(file.last_modified().unwrap_or_default());
        if file.is_dir() {
            output.add_directory(file.name(), options)?;
            continue;
        }
        output.start_file(file.name(), options)?;
        io::copy(&mut file, output)?;
    }
    Ok(())
}

fn read_bundle_name(reader: &mut ZipArchive<File>) -> Result<String> {
    for i in 0..reader.len() {
        let name = reader.by_index(i)?.name().to_owned();
        if name.starts_with("Payload/")
            && name.ends_with(".app/Info.plist")
            && !name.contains("/Watch/")
        {
            let app = name
                .trim_start_matches("Payload/")
                .trim_end_matches(".app/Info.plist");
            return Ok(app.to_owned());
        }
    }
    bail!("无法从 IPA 中读取主 App 名称")
}

fn read_sinf_paths_from_manifest(reader: &mut ZipArchive<File>) -> Result<Option<Vec<String>>> {
    for i in 0..reader.len() {
        let mut file = reader.by_index(i)?;
        if !file.name().ends_with(".app/SC_Info/Manifest.plist") || file.is_dir() {
            continue;
        }
        let mut data = Vec::new();
        file.read_to_end(&mut data)?;
        let plist = Value::from_reader(Cursor::new(data.as_slice()))?;
        let paths = plist
            .as_dictionary()
            .and_then(|dict| dict.get("SinfPaths"))
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_string)
                    .map(ToOwned::to_owned)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        if !paths.is_empty() {
            return Ok(Some(paths));
        }
    }
    Ok(None)
}

fn read_bundle_executable(reader: &mut ZipArchive<File>) -> Result<String> {
    for i in 0..reader.len() {
        let mut file = reader.by_index(i)?;
        if !file.name().starts_with("Payload/")
            || !file.name().ends_with(".app/Info.plist")
            || file.name().contains("/Watch/")
            || file.is_dir()
        {
            continue;
        }
        let mut data = Vec::new();
        file.read_to_end(&mut data)?;
        let plist = Value::from_reader(Cursor::new(data.as_slice()))?;
        if let Some(executable) = plist
            .as_dictionary()
            .and_then(|dict| dict.get("CFBundleExecutable"))
            .and_then(Value::as_string)
        {
            return Ok(executable.to_owned());
        }
    }
    bail!("无法从 Info.plist 中读取 CFBundleExecutable")
}

fn parse_sinf_data(values: &[Value]) -> Result<Vec<Vec<u8>>> {
    values
        .iter()
        .map(|value| {
            value
                .as_dictionary()
                .and_then(|dict| dict.get("sinf"))
                .and_then(Value::as_data)
                .map(ToOwned::to_owned)
                .ok_or_else(|| anyhow!("sinf 响应数据格式不正确"))
        })
        .collect()
}
