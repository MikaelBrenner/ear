use std::{
    fs,
    path::{Path, PathBuf},
};

use crate::{
    domain::LocalModelEngine,
    error::{EarError, EarResult},
};

const WHISPER_HF_BASE: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main";
const PARAKEET_V2_HF_BASE: &str =
    "https://huggingface.co/istupakov/parakeet-tdt-0.6b-v2-onnx/resolve/main";
const PARAKEET_V3_HF_BASE: &str =
    "https://huggingface.co/istupakov/parakeet-tdt-0.6b-v3-onnx/resolve/main";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelArtifact {
    pub relative_path: String,
    pub url: String,
    pub size_bytes: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalModelSpec {
    pub id: String,
    pub display_name: String,
    pub engine: LocalModelEngine,
    pub quantization: String,
    pub disk_size_mb: u64,
    pub estimated_ram_mb: u64,
    pub languages: String,
    pub artifacts: Vec<ModelArtifact>,
}

impl LocalModelSpec {
    pub fn total_bytes(&self) -> u64 {
        self.artifacts
            .iter()
            .map(|artifact| artifact.size_bytes)
            .sum()
    }
}

pub fn local_model_catalog() -> Vec<LocalModelSpec> {
    vec![
        whisper_spec(
            "whisper-tiny",
            "Whisper Tiny",
            "F16",
            75,
            250,
            "100+ languages",
            "ggml-tiny.bin",
            77_691_713,
            "be07e048e1e599ad46341c8d2a135645097a538221678b7acdd1b1919c6e1b21",
        ),
        whisper_spec(
            "whisper-base",
            "Whisper Base",
            "F16",
            142,
            350,
            "100+ languages",
            "ggml-base.bin",
            147_951_465,
            "60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe",
        ),
        whisper_spec(
            "whisper-small",
            "Whisper Small (Q5)",
            "Q5_1",
            190,
            650,
            "100+ languages",
            "ggml-small-q5_1.bin",
            190_085_487,
            "ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb",
        ),
        whisper_spec(
            "whisper-medium",
            "Whisper Medium (Q5)",
            "Q5_0",
            539,
            1_400,
            "100+ languages",
            "ggml-medium-q5_0.bin",
            539_212_467,
            "19fea4b380c3a618ec4723c3eef2eb785ffba0d0538cf43f8f235e7b3b34220f",
        ),
        whisper_spec(
            "whisper-large-v3-turbo-q5",
            "Whisper Large v3 Turbo (Q5)",
            "Q5_0",
            574,
            1_500,
            "100+ languages",
            "ggml-large-v3-turbo-q5_0.bin",
            574_041_195,
            "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2",
        ),
        whisper_spec(
            "whisper-large-v3-turbo-q8",
            "Whisper Large v3 Turbo (Q8)",
            "Q8_0",
            874,
            2_000,
            "100+ languages",
            "ggml-large-v3-turbo-q8_0.bin",
            874_188_075,
            "317eb69c11673c9de1e1f0d459b253999804ec71ac4c23c17ecf5fbe24e259a1",
        ),
        LocalModelSpec {
            id: "parakeet-tdt-0.6b-v2-int8".to_string(),
            display_name: "NVIDIA Parakeet TDT v2 (Int8)".to_string(),
            engine: LocalModelEngine::Parakeet,
            quantization: "Int8 ONNX".to_string(),
            disk_size_mb: 661,
            estimated_ram_mb: 1_100,
            languages: "English".to_string(),
            artifacts: vec![
                parakeet_file(
                    PARAKEET_V2_HF_BASE,
                    "encoder-model.int8.onnx",
                    652_184_014,
                    "3e0581fda6ab843888b51e56d7ee78b6d5bc3237ec113af1f732d1d5286aa155",
                ),
                parakeet_file(
                    PARAKEET_V2_HF_BASE,
                    "decoder_joint-model.int8.onnx",
                    8_998_286,
                    "a449f49acd68979d418651dd2dcb737cc0f1bf0225e009e29ee326354edbf7d3",
                ),
                parakeet_file(
                    PARAKEET_V2_HF_BASE,
                    "nemo128.onnx",
                    139_764,
                    "a9fde1486ebfcc08f328d75ad4610c67835fea58c73ba57e3209a6f6cf019e9f",
                ),
                parakeet_file(
                    PARAKEET_V2_HF_BASE,
                    "vocab.txt",
                    9_384,
                    "ec182b70dd42113aff6c5372c75cac58c952443eb22322f57bbd7f53977d497d",
                ),
                parakeet_file(
                    PARAKEET_V2_HF_BASE,
                    "config.json",
                    97,
                    "666903c76b9798caf2c210afd4f6cd60b08a8dbf9800ec8d7a3bc0d2148ac466",
                ),
            ],
        },
        LocalModelSpec {
            id: "parakeet-tdt-0.6b-v3-int8".to_string(),
            display_name: "NVIDIA Parakeet TDT v3 (Int8)".to_string(),
            engine: LocalModelEngine::Parakeet,
            quantization: "Int8 ONNX".to_string(),
            disk_size_mb: 671,
            estimated_ram_mb: 1_200,
            languages: "25 European languages".to_string(),
            artifacts: vec![
                parakeet_file(
                    PARAKEET_V3_HF_BASE,
                    "encoder-model.int8.onnx",
                    652_183_999,
                    "6139d2fa7e1b086097b277c7149725edbab89cc7c7ae64b23c741be4055aff09",
                ),
                parakeet_file(
                    PARAKEET_V3_HF_BASE,
                    "decoder_joint-model.int8.onnx",
                    18_202_004,
                    "eea7483ee3d1a30375daedc8ed83e3960c91b098812127a0d99d1c8977667a70",
                ),
                parakeet_file(
                    PARAKEET_V3_HF_BASE,
                    "nemo128.onnx",
                    139_764,
                    "a9fde1486ebfcc08f328d75ad4610c67835fea58c73ba57e3209a6f6cf019e9f",
                ),
                parakeet_file(
                    PARAKEET_V3_HF_BASE,
                    "vocab.txt",
                    93_939,
                    "d58544679ea4bc6ac563d1f545eb7d474bd6cfa467f0a6e2c1dc1c7d37e3c35d",
                ),
                parakeet_file(
                    PARAKEET_V3_HF_BASE,
                    "config.json",
                    97,
                    "666903c76b9798caf2c210afd4f6cd60b08a8dbf9800ec8d7a3bc0d2148ac466",
                ),
            ],
        },
    ]
}

pub fn find_catalog_entry(model_id: &str) -> Option<LocalModelSpec> {
    local_model_catalog()
        .into_iter()
        .find(|entry| entry.id == model_id)
}

pub fn validate_model_id(model_id: &str) -> EarResult<()> {
    let valid = !model_id.is_empty()
        && model_id.len() <= 128
        && model_id.bytes().all(|byte| {
            byte.is_ascii_lowercase()
                || byte.is_ascii_digit()
                || byte == b'-'
                || byte == b'_'
                || byte == b'.'
        });
    if valid && !model_id.contains("..") {
        Ok(())
    } else {
        Err(EarError::Model(format!(
            "invalid local model ID '{model_id}'"
        )))
    }
}

pub fn model_load_path(models_root: &Path, spec: &LocalModelSpec) -> EarResult<PathBuf> {
    validate_model_id(&spec.id)?;
    match spec.engine {
        LocalModelEngine::Whisper => {
            let primary = spec.artifacts.first().ok_or_else(|| {
                EarError::Model(format!("model '{}' defines no weight file", spec.id))
            })?;
            artifact_target_path(models_root, spec, primary)
        }
        LocalModelEngine::Parakeet => Ok(models_root.join("parakeet").join(&spec.id)),
    }
}

pub fn artifact_target_path(
    models_root: &Path,
    spec: &LocalModelSpec,
    artifact: &ModelArtifact,
) -> EarResult<PathBuf> {
    validate_model_id(&spec.id)?;
    let relative = Path::new(&artifact.relative_path);
    if relative.is_absolute()
        || relative.components().any(|component| {
            matches!(
                component,
                std::path::Component::ParentDir
                    | std::path::Component::RootDir
                    | std::path::Component::Prefix(_)
            )
        })
    {
        return Err(EarError::Model(format!(
            "unsafe artifact path '{}' for '{}'",
            artifact.relative_path, spec.id
        )));
    }
    Ok(match spec.engine {
        LocalModelEngine::Whisper => models_root.join("whisper").join(relative),
        LocalModelEngine::Parakeet => models_root.join("parakeet").join(&spec.id).join(relative),
    })
}

pub fn is_spec_downloaded(models_root: &Path, spec: &LocalModelSpec) -> bool {
    if spec.artifacts.is_empty() {
        return false;
    }
    spec.artifacts.iter().all(|artifact| {
        let Ok(path) = artifact_target_path(models_root, spec, artifact) else {
            return false;
        };
        let Ok(meta) = fs::metadata(&path) else {
            return false;
        };
        meta.is_file()
            && meta.len() > 0
            && (artifact.size_bytes == 0 || meta.len() == artifact.size_bytes)
    })
}

#[allow(clippy::too_many_arguments)]
fn whisper_spec(
    id: &str,
    display_name: &str,
    quantization: &str,
    disk_size_mb: u64,
    estimated_ram_mb: u64,
    languages: &str,
    filename: &str,
    size_bytes: u64,
    sha256: &str,
) -> LocalModelSpec {
    LocalModelSpec {
        id: id.to_string(),
        display_name: display_name.to_string(),
        engine: LocalModelEngine::Whisper,
        quantization: quantization.to_string(),
        disk_size_mb,
        estimated_ram_mb,
        languages: languages.to_string(),
        artifacts: vec![ModelArtifact {
            relative_path: filename.to_string(),
            url: format!("{WHISPER_HF_BASE}/{filename}"),
            size_bytes,
            sha256: sha256.to_string(),
        }],
    }
}

fn parakeet_file(base: &str, filename: &str, size_bytes: u64, sha256: &str) -> ModelArtifact {
    ModelArtifact {
        relative_path: filename.to_string(),
        url: format!("{base}/{filename}"),
        size_bytes,
        sha256: sha256.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_contains_all_eight_models_with_valid_sha256() {
        let catalog = local_model_catalog();
        assert_eq!(catalog.len(), 8);
        assert_eq!(
            catalog
                .iter()
                .filter(|entry| entry.engine == LocalModelEngine::Whisper)
                .count(),
            6
        );
        assert_eq!(
            catalog
                .iter()
                .filter(|entry| entry.engine == LocalModelEngine::Parakeet)
                .count(),
            2
        );
        for spec in catalog {
            assert!(!spec.artifacts.is_empty());
            for artifact in spec.artifacts {
                assert_eq!(artifact.sha256.len(), 64, "bad sha256 for {}", spec.id);
                assert!(artifact.size_bytes > 0);
                assert!(artifact.url.starts_with("https://"));
            }
        }
    }
}
