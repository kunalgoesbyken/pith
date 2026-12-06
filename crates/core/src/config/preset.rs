use serde::{Deserialize, Serialize};

use super::catalog::{self, ModelEntry, ModelSpec};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum ModelPreset {
    #[serde(rename = "granite4-350m", alias = "small", alias = "lfm2.5-350m")]
    Granite4,
    #[serde(rename = "standard", alias = "lfm2.5-1.2b")]
    Standard,
    #[serde(rename = "large", alias = "qwen3.5-0.8b")]
    Large,
    #[serde(rename = "qwen3.5-2b")]
    Qwen35Large,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hardware {
    pub ram_mib: u64,
    pub cores: usize,
}

impl ModelPreset {
    pub const ALL: [Self; 4] = [
        Self::Granite4,
        Self::Standard,
        Self::Large,
        Self::Qwen35Large,
    ];

    pub fn entry(self) -> &'static ModelEntry {
        match self {
            Self::Granite4 => &catalog::GRANITE4_350M,
            Self::Standard => &catalog::STANDARD,
            Self::Large => &catalog::LARGE,
            Self::Qwen35Large => &catalog::QWEN35_2B,
        }
    }

    pub fn label(self) -> &'static str {
        self.entry().name
    }

    pub fn loaded_mib(self) -> u64 {
        self.entry().loaded_mib
    }

    pub fn spec(self) -> &'static ModelSpec {
        &self.entry().spec
    }

    fn fits(self, hardware: Hardware) -> bool {
        let entry = self.entry();
        entry.fit.as_ref().is_some_and(|fit| {
            hardware.ram_mib >= entry.loaded_mib + fit.other_apps_mib
                && hardware.cores >= fit.min_cores
        })
    }
}

pub fn available_cores() -> usize {
    std::thread::available_parallelism().map_or(1, |cores| cores.get())
}

impl Hardware {
    pub fn detect(ram_mib: u64) -> Self {
        Self {
            ram_mib,
            cores: available_cores(),
        }
    }

    pub fn recommended_model(self) -> ModelPreset {
        ModelPreset::ALL
            .into_iter()
            .rev()
            .find(|preset| preset.fits(self))
            .unwrap_or(ModelPreset::ALL[0])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEX_REVISION: usize = 40;
    const HEX_CHECKSUM: usize = 64;
    const PARTIAL_TAG: usize = 8;
    const HOST: &str = "https://huggingface.co/";

    #[test]
    fn bars_count_the_cutoffs_a_measurement_beats() {
        use super::super::catalog::{ACCURACY_CUTOFFS_PCT, Measured, SPEED_CUTOFFS_MS};
        let at = |keystroke_ms, right_pct| Measured {
            keystroke_ms,
            right_pct,
        };
        assert!(SPEED_CUTOFFS_MS.is_sorted_by(|slower, faster| slower > faster));
        assert!(ACCURACY_CUTOFFS_PCT.is_sorted_by(|lower, higher| lower < higher));
        let all = SPEED_CUTOFFS_MS.len() as u8;
        assert_eq!(at(SPEED_CUTOFFS_MS[0], 100).speed_bars(), 0);
        assert_eq!(at(SPEED_CUTOFFS_MS[0] - 1, 100).speed_bars(), 1);
        assert_eq!(at(1, 100).speed_bars(), all);
        let all = ACCURACY_CUTOFFS_PCT.len() as u8;
        assert_eq!(at(1, ACCURACY_CUTOFFS_PCT[0] - 1).accuracy_bars(), 0);
        assert_eq!(at(1, ACCURACY_CUTOFFS_PCT[0]).accuracy_bars(), 1);
        assert_eq!(at(1, 100).accuracy_bars(), all);
    }
    const IDS: [(&str, ModelPreset); 4] = [
        ("granite4-350m", ModelPreset::Granite4),
        ("standard", ModelPreset::Standard),
        ("large", ModelPreset::Large),
        ("qwen3.5-2b", ModelPreset::Qwen35Large),
    ];
    const REMOVED_IDS: [(&str, ModelPreset); 4] = [
        ("small", ModelPreset::Granite4),
        ("lfm2.5-350m", ModelPreset::Granite4),
        ("lfm2.5-1.2b", ModelPreset::Standard),
        ("qwen3.5-0.8b", ModelPreset::Large),
    ];

    #[derive(Deserialize, Serialize)]
    struct Holder {
        model: ModelPreset,
    }

    fn parse(id: &str) -> Result<ModelPreset, String> {
        toml_edit::de::from_str::<Holder>(&format!("model = \"{id}\""))
            .map(|holder| holder.model)
            .map_err(|error| error.to_string())
    }

    #[test]
    fn every_id_round_trips_and_a_removed_one_loads_as_its_replacement() {
        let written = |preset| toml_edit::ser::to_string(&Holder { model: preset }).unwrap();
        for (id, preset) in IDS {
            assert_eq!(parse(id), Ok(preset), "{id}");
            assert_eq!(written(preset).trim(), format!("model = \"{id}\""));
        }
        assert_eq!(
            IDS.len(),
            ModelPreset::ALL.len(),
            "every preset has an id row"
        );
        for (removed, preset) in REMOVED_IDS {
            assert_eq!(parse(removed), Ok(preset), "{removed}");
            assert!(!written(preset).contains(removed), "{removed}");
        }
    }

    #[test]
    fn an_unknown_id_is_an_error_that_lists_the_known_ones() {
        for id in ["lite", "Small", "", "qwen3.5", "qwen3.5-0.8B", " small"] {
            let error = parse(id).unwrap_err();
            assert!(error.contains("unknown variant"), "{id}: {error}");
            assert!(error.contains("granite4-350m"), "{id}: {error}");
        }
    }

    #[test]
    fn the_catalog_has_no_duplicates_and_every_file_is_pinned() {
        let specs: Vec<&ModelSpec> = ModelPreset::ALL
            .into_iter()
            .map(ModelPreset::spec)
            .collect();
        for (index, spec) in specs.iter().enumerate() {
            let name = ModelPreset::ALL[index].label();
            let rest = spec.url.strip_prefix(HOST).unwrap_or_default();
            let parts: Vec<&str> = rest.split('/').collect();
            assert_eq!(parts.len(), 5, "{name} {}", spec.url);
            assert_eq!(parts[2], "resolve", "{name}");
            assert_eq!(parts[3].len(), HEX_REVISION, "{name} pinned revision");
            assert!(parts[3].bytes().all(|b| b.is_ascii_hexdigit()), "{name}");
            assert_eq!(parts[4], spec.file, "{name}");
            assert!(spec.file.ends_with(".gguf"), "{name}");
            assert_eq!(spec.sha256.len(), HEX_CHECKSUM, "{name}");
            assert!(spec.sha256.bytes().all(|b| b.is_ascii_hexdigit()), "{name}");
            assert!(spec.bytes > 0, "{name}");
            for other in &specs[index + 1..] {
                assert_ne!(spec.file, other.file, "{name}");
                assert_ne!(spec.url, other.url, "{name}");
                assert_ne!(
                    spec.sha256[..PARTIAL_TAG],
                    other.sha256[..PARTIAL_TAG],
                    "{name}"
                );
            }
        }
    }

    #[test]
    fn the_catalog_is_listed_smallest_download_first_with_every_field_filled() {
        let sizes: Vec<u64> = ModelPreset::ALL.iter().map(|p| p.spec().bytes).collect();
        assert!(sizes.windows(2).all(|pair| pair[0] < pair[1]), "{sizes:?}");
        for preset in ModelPreset::ALL {
            let entry = preset.entry();
            assert!(
                !entry.name.is_empty() && !entry.maker.is_empty(),
                "{preset:?}"
            );
            assert!(entry.about.ends_with('.'), "{preset:?}");
            assert!(
                entry.loaded_mib * 1024 * 1024 > entry.spec.bytes,
                "{preset:?}"
            );
            let measured = &entry.measured;
            assert!(measured.keystroke_ms > 0, "{preset:?}");
            assert!((1..=100).contains(&measured.right_pct), "{preset:?}");
        }
    }

    #[test]
    fn the_three_smallest_can_be_recommended_with_unchanged_thresholds() {
        let with_fit: Vec<ModelPreset> = ModelPreset::ALL
            .into_iter()
            .filter(|preset| preset.entry().fit.is_some())
            .collect();
        assert_eq!(
            with_fit,
            [
                ModelPreset::Granite4,
                ModelPreset::Standard,
                ModelPreset::Large
            ]
        );
        let gib = 1024;
        for (ram_mib, cores, expected) in [
            (0, 0, ModelPreset::Granite4),
            (1024, 1, ModelPreset::Granite4),
            (2 * gib, 8, ModelPreset::Granite4),
            (5 * gib + 589, 8, ModelPreset::Granite4),
            (5 * gib + 590, 4, ModelPreset::Standard),
            (5 * gib + 590, 3, ModelPreset::Granite4),
            (16 * gib, 4, ModelPreset::Standard),
            (16 * gib, 11, ModelPreset::Standard),
            (12 * gib + 1269, 12, ModelPreset::Standard),
            (12 * gib + 1270, 12, ModelPreset::Large),
            (12 * gib + 1270, 11, ModelPreset::Standard),
            (64 * gib, 64, ModelPreset::Large),
        ] {
            let hardware = Hardware { ram_mib, cores };
            assert_eq!(hardware.recommended_model(), expected, "{ram_mib} {cores}");
        }
    }
}
