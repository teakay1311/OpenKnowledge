use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelManifestEntry {
    pub id: &'static str,
    pub name: &'static str,
    pub base_model: &'static str,
    pub repo: &'static str,
    pub filename: &'static str,
    pub revision: &'static str,
    pub expected_bytes: u64,
    pub sha256: &'static str,
    pub quantization: &'static str,
    pub tier_label: &'static str,
    pub size_label: &'static str,
    pub context_size: u32,
    pub recommended_ram_gb: u64,
    pub license: &'static str,
    pub manifest_approved: bool,
}

impl ModelManifestEntry {
    pub fn download_url(&self) -> String {
        format!(
            "https://huggingface.co/{}/resolve/{}/{}",
            self.repo, self.revision, self.filename
        )
    }

    pub fn license_page_url(&self) -> String {
        format!("https://huggingface.co/{}", self.repo)
    }
}

/// Authoritative 2-model catalog verified against live Hugging Face LFS metadata (Spec J §1, F §8.1).
/// Only Qwen3 0.6B and Qwen3 1.7B GGUF Q4_K_M are permitted; no third model may be added.
pub const MODEL_CATALOG: [ModelManifestEntry; 2] = [
    ModelManifestEntry {
        id: "qwen3-0.6b",
        name: "Qwen3 0.6B",
        base_model: "Qwen/Qwen3-0.6B",
        repo: "bartowski/Qwen_Qwen3-0.6B-GGUF",
        filename: "Qwen_Qwen3-0.6B-Q4_K_M.gguf",
        revision: "60b85c0e3d8fe0f6474f406922a26d12aca4550d",
        expected_bytes: 484_220_320,
        sha256: "9acfc1e001311f34b4252001b626f2e466d592a42065f66571bff3790d4e1b14",
        quantization: "GGUF Q4_K_M",
        tier_label: "Nhẹ · Phản hồi nhanh",
        size_label: "484 MB",
        context_size: 2048,
        recommended_ram_gb: 8,
        license: "Apache-2.0 (base Qwen/Qwen3-0.6B; third-party GGUF conversion by bartowski)",
        manifest_approved: true,
    },
    ModelManifestEntry {
        id: "qwen3-1.7b",
        name: "Qwen3 1.7B",
        base_model: "Qwen/Qwen3-1.7B",
        repo: "bartowski/Qwen_Qwen3-1.7B-GGUF",
        filename: "Qwen_Qwen3-1.7B-Q4_K_M.gguf",
        revision: "dcb19155b962dbb6389f4691a982043a8e651022",
        expected_bytes: 1_282_439_584,
        sha256: "72c5c3cb38fa32d5256e2fe30d03e7a64c6c79e668ad84057e3bd66e250b24fb",
        quantization: "GGUF Q4_K_M",
        tier_label: "Nâng cao · Tổng hợp chi tiết hơn",
        size_label: "1,28 GB",
        context_size: 4096,
        recommended_ram_gb: 16,
        license: "Apache-2.0 (base Qwen/Qwen3-1.7B; third-party GGUF conversion by bartowski)",
        manifest_approved: true,
    },
];

pub fn find_model_manifest(model_id: &str) -> Option<&'static ModelManifestEntry> {
    MODEL_CATALOG.iter().find(|m| m.id == model_id)
}

pub fn is_allowed_download_host(host: &str) -> bool {
    let h = host.to_ascii_lowercase();
    let prod_ok = h == "huggingface.co"
        || h.ends_with(".huggingface.co")
        || h == "hf.co"
        || h.ends_with(".hf.co")
        || h.ends_with(".xethub.hf.co");
    if prod_ok {
        return true;
    }
    cfg!(test) && (h == "127.0.0.1" || h == "localhost")
}

pub fn is_allowed_download_url(url: &reqwest::Url) -> bool {
    let Some(host) = url.host_str() else {
        return false;
    };
    if !is_allowed_download_host(host) {
        return false;
    }
    let scheme = url.scheme();
    if scheme == "https" {
        return true;
    }
    cfg!(test) && scheme == "http" && (host == "127.0.0.1" || host == "localhost")
}
