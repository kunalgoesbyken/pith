pub struct ModelSpec {
    pub file: &'static str,
    pub url: &'static str,
    pub bytes: u64,
    pub sha256: &'static str,
}

pub struct Fit {
    pub other_apps_mib: u64,
    pub min_cores: usize,
}

pub struct ModelEntry {
    pub name: &'static str,
    pub maker: &'static str,
    pub about: &'static str,
    pub loaded_mib: u64,
    pub fit: Option<Fit>,
    pub spec: ModelSpec,
}

pub const SMALL: ModelEntry = ModelEntry {
    name: "SmolLM2 360M",
    maker: "Hugging Face",
    about: "Small and quick. Works best in English.",
    loaded_mib: 370,
    fit: Some(Fit {
        other_apps_mib: 0,
        min_cores: 0,
    }),
    spec: ModelSpec {
        file: "SmolLM2-360M.Q4_K_M.gguf",
        url: "https://huggingface.co/QuantFactory/SmolLM2-360M-GGUF/resolve/38cd16bc62ab1b1f0d320be8b518ac2fd80faa88/SmolLM2-360M.Q4_K_M.gguf",
        bytes: 270_589_952,
        sha256: "be3035f2b21abe1038dbb1b9212791353715020bbc71265bde00da129ec320e6",
    },
};

pub const STANDARD: ModelEntry = ModelEntry {
    name: "Qwen3 0.6B",
    maker: "Alibaba Qwen",
    about: "Many languages. A good all-round choice.",
    loaded_mib: 590,
    fit: Some(Fit {
        other_apps_mib: 5 * 1024,
        min_cores: 4,
    }),
    spec: ModelSpec {
        file: "Qwen3-0.6B-Base.Q4_K_M.gguf",
        url: "https://huggingface.co/mradermacher/Qwen3-0.6B-Base-GGUF/resolve/b8b11a6dbbb14c739e25018f3f77abac860c28f4/Qwen3-0.6B-Base.Q4_K_M.gguf",
        bytes: 396_704_960,
        sha256: "1c728e4fe4abb28cde33b59cd66396e62b2ef755f53db44cdb54e9655b863782",
    },
};

pub const LARGE: ModelEntry = ModelEntry {
    name: "Qwen3 1.7B",
    maker: "Alibaba Qwen",
    about: "Many languages. Bigger and slower than Qwen3 0.6B.",
    loaded_mib: 1270,
    fit: Some(Fit {
        other_apps_mib: 12 * 1024,
        min_cores: 12,
    }),
    spec: ModelSpec {
        file: "Qwen3-1.7B-Base.Q4_K_M.gguf",
        url: "https://huggingface.co/mradermacher/Qwen3-1.7B-Base-GGUF/resolve/7b0494b4ddf6e7aa1ca2da0b2f398be382dd0ea8/Qwen3-1.7B-Base.Q4_K_M.gguf",
        bytes: 1_107_409_024,
        sha256: "8b5d946a169e62dd49444be8858c8a7f06067573de990b2bc19380d3a260b5fa",
    },
};

pub const QWEN35_0_8B: ModelEntry = ModelEntry {
    name: "Qwen3.5 0.8B",
    maker: "Alibaba Qwen",
    about: "Newer Qwen. Covers 201 languages.",
    loaded_mib: 1200,
    fit: None,
    spec: ModelSpec {
        file: "Qwen3.5-0.8B-Base.Q4_K_M.gguf",
        url: "https://huggingface.co/mradermacher/Qwen3.5-0.8B-Base-GGUF/resolve/d98ffedc21f95bcd34909d356dffa47cffcd0066/Qwen3.5-0.8B-Base.Q4_K_M.gguf",
        bytes: 529_297_536,
        sha256: "99fe51dc14029f8fb69c9c90a8c59ce733488df22a2de09f4e69203bf1e9fd93",
    },
};

pub const LFM25_350M: ModelEntry = ModelEntry {
    name: "LFM2.5 350M",
    maker: "Liquid AI",
    about: "Built to run fast on a PC. LFM Open License.",
    loaded_mib: 340,
    fit: None,
    spec: ModelSpec {
        file: "LFM2.5-350M-Base-Q4_K_M.gguf",
        url: "https://huggingface.co/chartreuse-verte/LFM2.5-350M-Base-GGUF/resolve/b67520d572ab5d7caa2db719e541a3e1221dac73/LFM2.5-350M-Base-Q4_K_M.gguf",
        bytes: 229_310_784,
        sha256: "d258e2676d87fb0ffccdc1ccb94a8a84cf3662d31781ab7d99295735960c90c1",
    },
};

pub const GRANITE4_350M: ModelEntry = ModelEntry {
    name: "Granite 4.0 350M",
    maker: "IBM",
    about: "Very small and quick to answer.",
    loaded_mib: 430,
    fit: None,
    spec: ModelSpec {
        file: "granite-4.0-350m-base-Q4_K_M.gguf",
        url: "https://huggingface.co/ibm-granite/granite-4.0-350m-base-GGUF/resolve/b2628819fb4e3ee4a42988e532483124b3366bd2/granite-4.0-350m-base-Q4_K_M.gguf",
        bytes: 236_979_072,
        sha256: "2c22ed74d6c11791eb017886e1356ae11a6b8207b1ab2c1dfee047370110389a",
    },
};

pub const LFM25_1_2B: ModelEntry = ModelEntry {
    name: "LFM2.5 1.2B",
    maker: "Liquid AI",
    about: "A bigger Liquid model that stays light on memory. LFM Open License.",
    loaded_mib: 830,
    fit: None,
    spec: ModelSpec {
        file: "LFM2.5-1.2B-Base-Q4_K_M.gguf",
        url: "https://huggingface.co/LiquidAI/LFM2.5-1.2B-Base-GGUF/resolve/ff14effbc3d8eb8823f53a5c9b0ebf7419b57c68/LFM2.5-1.2B-Base-Q4_K_M.gguf",
        bytes: 730_894_528,
        sha256: "c0721eae3cc8bdce34b9c4d14bb7f63ea128ca6cb888f7a2e991ebadb45b1a5d",
    },
};

pub const QWEN35_2B: ModelEntry = ModelEntry {
    name: "Qwen3.5 2B",
    maker: "Alibaba Qwen",
    about: "Newer Qwen, the biggest here. Needs the most memory and time.",
    loaded_mib: 1910,
    fit: None,
    spec: ModelSpec {
        file: "Qwen3.5-2B-Base.Q4_K_M.gguf",
        url: "https://huggingface.co/mradermacher/Qwen3.5-2B-Base-GGUF/resolve/85875686059c8887714b9cfbe4f091efc5484a2d/Qwen3.5-2B-Base.Q4_K_M.gguf",
        bytes: 1_274_396_800,
        sha256: "1c42c644e4018f02ddf736e08426aa4597ba76f9de2aa649ef4cd669231743d3",
    },
};
