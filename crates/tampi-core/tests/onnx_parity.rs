mod common;

use common::{model_path, workspace};
use tampi_core::{decode::*, encoder::*, onnx::*, preprocess::*};

#[derive(serde::Deserialize)]
struct Reference {
    model_id: String,
    embeddings: std::collections::BTreeMap<String, Vec<f32>>,
}

fn reference() -> Reference {
    let path = workspace().join("fixtures").join("reference_embeddings.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn tensor(name: &str) -> Vec<f32> {
    let path = workspace().join("fixtures").join("source").join(name);
    to_input_tensor(&decode_bytes(&read_file(&path).unwrap()).unwrap().small)
}

#[test]
fn missing_model_is_a_model_error() {
    assert!(matches!(
        OnnxEncoder::new(std::path::Path::new("no-such-model.onnx"), 1),
        Err(tampi_core::Error::Model(_))
    ));
}

#[test]
fn model_id_comes_from_metadata() {
    let Some(p) = model_path() else { return };
    assert_eq!(OnnxEncoder::new(&p, 1).unwrap().model_id(), "dinov3-vits16-cls-160-v1");
}

#[test]
fn rust_embeddings_match_pytorch_reference() {
    let Some(p) = model_path() else { return };
    let r = reference();
    assert_eq!(r.model_id, MODEL_ID);
    assert!(r.embeddings.len() >= 10);
    let mut enc = OnnxEncoder::new(&p, 2).unwrap();
    let mut min = f32::INFINITY;
    for (name, want) in &r.embeddings {
        let got = enc.encode_batch(&[tensor(name)]).unwrap();
        let c: f32 = got[0].iter().zip(want).map(|(a, b)| a * b).sum();
        assert!(c >= 0.995, "{name}: cosine {c}");
        min = min.min(c);
    }
    eprintln!("rust vs pytorch parity: min cosine {min:.6} over {} images", r.embeddings.len());
}

#[test]
fn batch_size_does_not_change_embeddings() {
    let Some(p) = model_path() else { return };
    let names: Vec<String> = reference().embeddings.keys().take(8).cloned().collect();
    let tensors: Vec<Vec<f32>> = names.iter().map(|n| tensor(n)).collect();
    let mut enc = OnnxEncoder::new(&p, 2).unwrap();
    let batched = enc.encode_batch(&tensors).unwrap();
    for (i, t) in tensors.iter().enumerate() {
        let single = enc.encode_batch(std::slice::from_ref(t)).unwrap();
        assert!(cosine(&batched[i], &single[0]) >= 0.99999, "{}", names[i]);
    }
}

#[test]
fn encoder_loads_model_from_path_with_spaces_and_non_ascii() {
    let Some(p) = model_path() else { return };
    let dir = tempfile::tempdir().unwrap().keep().join("Nama Saya ü");
    std::fs::create_dir_all(&dir).unwrap();
    let copy = dir.join("m.onnx");
    std::fs::copy(&p, &copy).unwrap();
    let enc = OnnxEncoder::new(&copy, 1);
    std::fs::remove_dir_all(dir.parent().unwrap()).ok();
    assert_eq!(enc.unwrap().model_id(), "dinov3-vits16-cls-160-v1");
}
