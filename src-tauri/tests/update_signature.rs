use base64::{engine::general_purpose::STANDARD, Engine};
use minisign_verify::{PublicKey, Signature};
use std::fs;

#[test]
#[ignore = "requires final installer and detached Tauri signature"]
fn verify_artifact() {
    let installer = std::env::var("HUNIT_QA_INSTALLER").unwrap();
    let config: serde_json::Value =
        serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
    assert_eq!(config["plugins"]["updater"]["requireSignedVersion"], true);
    let key = std::env::var("HUNIT_QA_PUBLIC").unwrap_or_else(|_| {
        config["plugins"]["updater"]["pubkey"]
            .as_str()
            .unwrap()
            .to_string()
    });
    let decode = |s: &str| String::from_utf8(STANDARD.decode(s.trim()).unwrap()).unwrap();
    let pubkey = PublicKey::decode(&decode(&key)).unwrap();
    let signature = Signature::decode(&decode(
        &fs::read_to_string(format!("{installer}.sig")).unwrap(),
    ))
    .unwrap();
    let mut data = fs::read(&installer).unwrap();
    pubkey.verify(&data, &signature, true).unwrap();
    assert!(signature
        .trusted_comment()
        .split('\t')
        .any(|s| s == concat!("version:", env!("CARGO_PKG_VERSION"))));
    data[0] ^= 1;
    assert!(pubkey.verify(&data, &signature, true).is_err());
}
