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

pub const SPEED_CUTOFFS_MS: [u32; 4] = [600, 300, 150, 60];
pub const ACCURACY_CUTOFFS_PCT: [u8; 4] = [45, 50, 55, 60];
pub const MEASURED_THREADS: usize = 4;

pub struct Measured {
    pub keystroke_ms: u32,
    pub right_pct: u8,
}

impl Measured {
    pub fn speed_bars(&self) -> u8 {
        bars(SPEED_CUTOFFS_MS.map(|cutoff| self.keystroke_ms < cutoff))
    }

    pub fn accuracy_bars(&self) -> u8 {
        bars(ACCURACY_CUTOFFS_PCT.map(|cutoff| self.right_pct >= cutoff))
    }
}

fn bars<const N: usize>(met: [bool; N]) -> u8 {
    met.into_iter().filter(|&met| met).count() as u8
}

pub struct ModelEntry {
    pub name: &'static str,
    pub maker: &'static str,
    pub about: &'static str,
    pub loaded_mib: u64,
    pub measured: Measured,
    pub fit: Option<Fit>,
    pub spec: ModelSpec,
}

pub const STANDARD: ModelEntry = ModelEntry {
    name: "Qwen3 0.6B",
    maker: "Alibaba Qwen",
    about: "Many languages. A good all-round choice.",
    loaded_mib: 590,
    measured: Measured {
        keystroke_ms: 53,
        right_pct: 57,
    },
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
    measured: Measured {
        keystroke_ms: 131,
        right_pct: 56,
    },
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

pub const GRANITE4_350M: ModelEntry = ModelEntry {
    name: "Granite 4.0 350M",
    maker: "IBM",
    about: "Very small and quick to answer.",
    loaded_mib: 430,
    measured: Measured {
        keystroke_ms: 32,
        right_pct: 55,
    },
    fit: Some(Fit {
        other_apps_mib: 0,
        min_cores: 0,
    }),
    spec: ModelSpec {
        file: "granite-4.0-350m-base-Q4_K_M.gguf",
        url: "https://huggingface.co/ibm-granite/granite-4.0-350m-base-GGUF/resolve/b2628819fb4e3ee4a42988e532483124b3366bd2/granite-4.0-350m-base-Q4_K_M.gguf",
        bytes: 236_979_072,
        sha256: "2c22ed74d6c11791eb017886e1356ae11a6b8207b1ab2c1dfee047370110389a",
    },
};

pub const QWEN35_2B: ModelEntry = ModelEntry {
    name: "Qwen3.5 2B",
    maker: "Alibaba Qwen",
    about: "Newer Qwen, the biggest here. Needs the most memory and time.",
    loaded_mib: 1910,
    measured: Measured {
        keystroke_ms: 837,
        right_pct: 63,
    },
    fit: None,
    spec: ModelSpec {
        file: "Qwen3.5-2B-Base.Q4_K_M.gguf",
        url: "https://huggingface.co/mradermacher/Qwen3.5-2B-Base-GGUF/resolve/85875686059c8887714b9cfbe4f091efc5484a2d/Qwen3.5-2B-Base.Q4_K_M.gguf",
        bytes: 1_274_396_800,
        sha256: "1c42c644e4018f02ddf736e08426aa4597ba76f9de2aa649ef4cd669231743d3",
    },
};
