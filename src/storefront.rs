pub fn country_from_storefront(storefront: &str) -> Option<&'static str> {
    let id = storefront.split('-').next()?;
    STORE_FRONTS.iter().find(|(_, v)| *v == id).map(|(k, _)| *k)
}

pub fn app_store_regions() -> &'static [Region] {
    APP_STORE_REGIONS
}

#[derive(Debug, Clone, Copy)]
pub struct Region {
    pub code: &'static str,
    pub name: &'static str,
}

const STORE_FRONTS: &[(&str, &str)] = &[
    ("AE", "143481"),
    ("AR", "143505"),
    ("AT", "143445"),
    ("AU", "143460"),
    ("BE", "143446"),
    ("BR", "143503"),
    ("CA", "143455"),
    ("CH", "143459"),
    ("CL", "143483"),
    ("CN", "143465"),
    ("CO", "143501"),
    ("DE", "143443"),
    ("DK", "143458"),
    ("ES", "143454"),
    ("FI", "143447"),
    ("FR", "143442"),
    ("GB", "143444"),
    ("HK", "143463"),
    ("ID", "143476"),
    ("IE", "143449"),
    ("IN", "143467"),
    ("IT", "143450"),
    ("JP", "143462"),
    ("KR", "143466"),
    ("MX", "143468"),
    ("MY", "143473"),
    ("NL", "143452"),
    ("NO", "143457"),
    ("NZ", "143461"),
    ("PH", "143474"),
    ("RU", "143469"),
    ("SE", "143456"),
    ("SG", "143464"),
    ("TH", "143475"),
    ("TR", "143480"),
    ("TW", "143470"),
    ("US", "143441"),
    ("VN", "143471"),
];

const APP_STORE_REGIONS: &[Region] = &[
    Region {
        code: "CN",
        name: "中国大陆",
    },
    Region {
        code: "US",
        name: "美国",
    },
    Region {
        code: "HK",
        name: "香港",
    },
    Region {
        code: "TW",
        name: "台湾",
    },
    Region {
        code: "JP",
        name: "日本",
    },
    Region {
        code: "KR",
        name: "韩国",
    },
    Region {
        code: "SG",
        name: "新加坡",
    },
    Region {
        code: "GB",
        name: "英国",
    },
    Region {
        code: "CA",
        name: "加拿大",
    },
    Region {
        code: "AU",
        name: "澳大利亚",
    },
    Region {
        code: "DE",
        name: "德国",
    },
    Region {
        code: "FR",
        name: "法国",
    },
    Region {
        code: "IT",
        name: "意大利",
    },
    Region {
        code: "ES",
        name: "西班牙",
    },
    Region {
        code: "NL",
        name: "荷兰",
    },
    Region {
        code: "BR",
        name: "巴西",
    },
    Region {
        code: "MX",
        name: "墨西哥",
    },
    Region {
        code: "IN",
        name: "印度",
    },
    Region {
        code: "TH",
        name: "泰国",
    },
    Region {
        code: "VN",
        name: "越南",
    },
    Region {
        code: "MY",
        name: "马来西亚",
    },
    Region {
        code: "PH",
        name: "菲律宾",
    },
    Region {
        code: "ID",
        name: "印度尼西亚",
    },
    Region {
        code: "TR",
        name: "土耳其",
    },
    Region {
        code: "RU",
        name: "俄罗斯",
    },
];
