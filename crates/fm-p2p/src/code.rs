use qrcode::{Color as QrColor, QrCode};
use rand::Rng;
use thiserror::Error;

use crate::types::P2pQrMatrix;

/// Lista de 64 palavras curtas, sem acento e fáceis de ditar em português/internacional.
const WORDLIST: [&str; 64] = [
    "tigre", "falcao", "lobo", "aguia", "panda", "lince", "coruja", "polvo", "orca", "puma",
    "zebra", "leao", "urso", "raposa", "cisne", "touro", "azul", "verde", "prata", "ouro", "rubi",
    "ambar", "coral", "ciano", "jade", "safira", "opala", "topazio", "cobre", "bronze", "perola",
    "ebano", "aurora", "cometa", "nebula", "astro", "cosmos", "pulsar", "orbita", "prisma",
    "vento", "trovao", "brisa", "chama", "neve", "nuvem", "mar", "rio", "monte", "ilha", "vales",
    "farol", "ponte", "torre", "porto", "trilha", "rocha", "pinho", "cedro", "lotus", "fogo",
    "raio", "onda", "estrela",
];

/// Erros de validação de código curto de pareamento P2P.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum PairingCodeError {
    #[error("o código está vazio")]
    Empty,
    #[error("formato inválido — use algo como 7-tigre-azul-49")]
    InvalidFormat,
}

/// Código curto validado + derivações criptográficas separadas (descoberta vs. PAKE).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedPairingCode {
    pub normalized: String,
    pub slot_hash: [u8; 32],
    pub pake_password: [u8; 32],
    pub rendezvous_namespace: String,
}

/// Gera um código curto legível no formato `<1-9>-<palavra1>-<palavra2>-<10-99>`,
/// ex.: `7-tigre-azul-49` (~19 bits de entropia + proteção anti-força-bruta 1-tentativa no PAKE).
pub fn generate_pairing_code() -> String {
    let mut rng = rand::rng();
    let prefix: u8 = rng.random_range(1..=9);
    let w1 = WORDLIST[rng.random_range(0..WORDLIST.len())];
    let mut w2_idx = rng.random_range(0..WORDLIST.len());
    if WORDLIST[w2_idx] == w1 {
        w2_idx = (w2_idx + 1) % WORDLIST.len();
    }
    let w2 = WORDLIST[w2_idx];
    let suffix: u8 = rng.random_range(10..=99);
    format!("{prefix}-{w1}-{w2}-{suffix}")
}

/// Normaliza um código digitado pelo usuário (minúsculas, espaços/underscores viram `-`,
/// removendo prefixo opcional `vagnarok://p2p/` caso tenha sido lido de um QR Code).
pub fn normalize_pairing_code(raw: &str) -> String {
    let trimmed = raw.trim();
    let stripped = trimmed
        .strip_prefix("vagnarok://p2p/")
        .or_else(|| trimmed.strip_prefix("p2p://code/"))
        .unwrap_or(trimmed);
    let mut out = String::with_capacity(stripped.len());
    let mut prev_dash = false;
    for ch in stripped.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if (ch == '-' || ch == '_' || ch.is_whitespace()) && !out.is_empty() && !prev_dash {
            out.push('-');
            prev_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    out
}

/// Deriva o identificador público de descoberta (nunca revela o segredo PAKE).
pub fn derive_slot_hash(normalized_code: &str) -> [u8; 32] {
    blake3::derive_key(
        "vagnarok-file-manager p2p discovery slot v1",
        normalized_code.as_bytes(),
    )
}

/// Deriva a senha usada exclusivamente no handshake SPAKE2 (separação de domínio criptográfico).
pub fn derive_pake_password(normalized_code: &str) -> [u8; 32] {
    blake3::derive_key(
        "vagnarok-file-manager p2p spake2 secret v1",
        normalized_code.as_bytes(),
    )
}

/// Namespace público usado no protocolo `libp2p-rendezvous` e como chave DHT Kademlia.
pub fn rendezvous_namespace_for_slot(slot_hash: &[u8; 32]) -> String {
    let mut hex = String::with_capacity(16);
    for b in &slot_hash[..8] {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{b:02x}");
    }
    format!("vagnarok-p2p-{hex}")
}

/// Valida e deriva todas as chaves a partir do código informado pelo usuário.
pub fn parse_pairing_code(raw: &str) -> Result<ParsedPairingCode, PairingCodeError> {
    let normalized = normalize_pairing_code(raw);
    if normalized.is_empty() {
        return Err(PairingCodeError::Empty);
    }
    let parts: Vec<&str> = normalized.split('-').collect();
    if parts.len() < 3 || normalized.len() < 6 || normalized.len() > 64 {
        return Err(PairingCodeError::InvalidFormat);
    }
    let slot_hash = derive_slot_hash(&normalized);
    let pake_password = derive_pake_password(&normalized);
    let rendezvous_namespace = rendezvous_namespace_for_slot(&slot_hash);
    Ok(ParsedPairingCode {
        normalized,
        slot_hash,
        pake_password,
        rendezvous_namespace,
    })
}

/// Gera uma matriz QR booleana para renderização vetorial na aba `p2p://code`.
pub fn qr_matrix_for_code(code: &str) -> P2pQrMatrix {
    let payload = format!("vagnarok://p2p/{code}");
    match QrCode::new(payload.as_bytes()) {
        Ok(qr) => {
            let side = qr.width();
            let modules = qr
                .to_colors()
                .into_iter()
                .map(|c| c == QrColor::Dark)
                .collect();
            P2pQrMatrix { side, modules }
        }
        Err(_) => P2pQrMatrix {
            side: 0,
            modules: Vec::new(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_and_parses_pairing_code_with_domain_separation() {
        let code = generate_pairing_code();
        let parsed = parse_pairing_code(&code).expect("generated code must parse");
        assert_eq!(parsed.normalized, code);
        assert_ne!(parsed.slot_hash, parsed.pake_password);
        assert!(parsed.rendezvous_namespace.starts_with("vagnarok-p2p-"));

        let from_qr = parse_pairing_code(&format!("  vagnarok://p2p/{}  ", code.to_uppercase()))
            .expect("qr payload must normalize");
        assert_eq!(from_qr, parsed);

        let qr = qr_matrix_for_code(&code);
        assert!(qr.side >= 21);
        assert_eq!(qr.modules.len(), qr.side * qr.side);
    }

    #[test]
    fn rejects_empty_or_malformed_codes() {
        assert_eq!(parse_pairing_code("   "), Err(PairingCodeError::Empty));
        assert_eq!(
            parse_pairing_code("abc"),
            Err(PairingCodeError::InvalidFormat)
        );
    }
}
