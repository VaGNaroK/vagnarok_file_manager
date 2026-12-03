use std::path::PathBuf;

use thiserror::Error;

/// Erros explícitos do backend `fm-telegram` tratados na camada de UI sem `unwrap()`.
#[derive(Debug, Error, Clone)]
pub enum TelegramError {
    #[error("credenciais da API do Telegram (api_id / api_hash) não configuradas")]
    MissingCredentials,

    #[error("credenciais inválidas: {0}")]
    InvalidCredentials(String),

    #[error("sessão não autorizada — faça login novamente")]
    NotAuthorized,

    #[error("verificação em duas etapas (2FA) necessária")]
    PasswordRequired { hint: Option<String> },

    #[error("senha 2FA incorreta")]
    InvalidPassword,

    #[error("código de login inválido ou expirado")]
    InvalidCode,

    #[error("token QR expirado — gerando novo código")]
    QrExpired,

    #[error("limite de requisições do Telegram (FLOOD_WAIT): aguarde {seconds}s")]
    FloodWait { seconds: u32 },

    #[error("operação cancelada pelo usuário")]
    Cancelled,

    #[error("arquivo excede o limite de upload único do Telegram ({limit_mb} MB)")]
    FileTooLarge { limit_mb: u64 },

    #[error("item não encontrado no Vagnarok Drive: {0}")]
    EntryNotFound(String),

    #[error("canal Vagnarok Drive indisponível: {0}")]
    Channel(String),

    #[error("catálogo remoto inválido ou corrompido: {0}")]
    Catalog(String),

    #[error("falha de criptografia local: {0}")]
    Crypto(String),

    #[error("falha de cache local: {0}")]
    Cache(String),

    #[error("falha de I/O em {path}: {message}")]
    Io { path: PathBuf, message: String },

    #[error("erro de rede/RPC do Telegram: {0}")]
    Rpc(String),
}

impl TelegramError {
    /// Tenta extrair segundos de espera de um erro `InvocationError` do `grammers`.
    pub fn from_invocation(err: grammers_mtsender::InvocationError) -> Self {
        match err {
            grammers_mtsender::InvocationError::Rpc(rpc) => {
                if rpc.name == "FLOOD_WAIT"
                    || rpc.name == "SLOWMODE_WAIT"
                    || rpc.name == "FLOOD_PREMIUM_WAIT"
                {
                    let seconds = rpc.value.unwrap_or(5);
                    return Self::FloodWait { seconds };
                }
                if rpc.name == "SESSION_PASSWORD_NEEDED" {
                    return Self::PasswordRequired { hint: None };
                }
                if rpc.name == "PASSWORD_HASH_INVALID" {
                    return Self::InvalidPassword;
                }
                if rpc.name == "PHONE_CODE_INVALID" || rpc.name == "PHONE_CODE_EXPIRED" {
                    return Self::InvalidCode;
                }
                if rpc.name == "AUTH_TOKEN_EXPIRED"
                    || rpc.name == "AUTH_TOKEN_INVALID"
                    || rpc.name == "AUTH_TOKEN_ALREADY_ACCEPTED"
                {
                    return Self::QrExpired;
                }
                if rpc.name == "AUTH_KEY_UNREGISTERED"
                    || rpc.name == "USER_DEACTIVATED"
                    || rpc.name == "USER_DEACTIVATED_BAN"
                    || rpc.name == "SESSION_REVOKED"
                    || rpc.name == "SESSION_EXPIRED"
                {
                    return Self::NotAuthorized;
                }
                Self::Rpc(format!("{} (código {})", rpc.name, rpc.code))
            }
            other => {
                let text = other.to_string();
                if let Some(seconds) = extract_flood_wait_from_text(&text) {
                    return Self::FloodWait { seconds };
                }
                Self::Rpc(text)
            }
        }
    }

    /// Extrai `FLOOD_WAIT` ou erro RPC encapsulado em `std::io::Error` (ex.: `upload_stream`).
    pub fn from_upload_io_error(err: std::io::Error) -> Self {
        let fallback_text = err.to_string();
        if let Some(inner) = err.into_inner()
            && let Ok(inv) = inner.downcast::<grammers_mtsender::InvocationError>()
        {
            return Self::from_invocation(*inv);
        }
        if let Some(seconds) = extract_flood_wait_from_text(&fallback_text) {
            return Self::FloodWait { seconds };
        }
        Self::Rpc(format!("falha no upload para o Telegram: {fallback_text}"))
    }

    /// Retorna o tempo de espera em segundos se este erro for um `FLOOD_WAIT`.
    pub fn flood_wait_seconds(&self) -> Option<u32> {
        match self {
            Self::FloodWait { seconds } => Some(*seconds),
            _ => None,
        }
    }
}

/// Faz parsing defensivo de `FLOOD_WAIT_X`, `FLOOD_PREMIUM_WAIT_X` ou `SLOWMODE_WAIT_X` em texto.
pub fn extract_flood_wait_from_text(text: &str) -> Option<u32> {
    let upper = text.to_ascii_uppercase();
    for marker in [
        "FLOOD_PREMIUM_WAIT_",
        "FLOOD_WAIT_",
        "SLOWMODE_WAIT_",
        "FLOOD_WAIT (",
    ] {
        if let Some(pos) = upper.find(marker) {
            let tail = &upper[pos + marker.len()..];
            let digits: String = tail.chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(secs) = digits.parse::<u32>()
                && secs > 0
            {
                return Some(secs);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use grammers_mtsender::{InvocationError, RpcError};

    use super::*;

    #[test]
    fn maps_401_session_password_needed_to_password_required() {
        let err = InvocationError::Rpc(RpcError {
            code: 401,
            name: "SESSION_PASSWORD_NEEDED".to_owned(),
            value: None,
            caused_by: None,
        });
        assert!(matches!(
            TelegramError::from_invocation(err),
            TelegramError::PasswordRequired { .. }
        ));
    }

    #[test]
    fn maps_401_auth_key_unregistered_to_not_authorized() {
        let err = InvocationError::Rpc(RpcError {
            code: 401,
            name: "AUTH_KEY_UNREGISTERED".to_owned(),
            value: None,
            caused_by: None,
        });
        assert!(matches!(
            TelegramError::from_invocation(err),
            TelegramError::NotAuthorized
        ));
    }

    #[test]
    fn maps_flood_premium_wait_and_wrapped_io_flood_wait() {
        let premium = InvocationError::Rpc(RpcError {
            code: 420,
            name: "FLOOD_PREMIUM_WAIT".to_owned(),
            value: Some(45),
            caused_by: None,
        });
        assert_eq!(
            TelegramError::from_invocation(premium).flood_wait_seconds(),
            Some(45)
        );

        let wrapped = std::io::Error::other(InvocationError::Rpc(RpcError {
            code: 420,
            name: "FLOOD_WAIT".to_owned(),
            value: Some(266),
            caused_by: None,
        }));
        assert_eq!(
            TelegramError::from_upload_io_error(wrapped).flood_wait_seconds(),
            Some(266)
        );
        assert_eq!(
            extract_flood_wait_from_text("rpc error: FLOOD_WAIT_19 on SaveFilePart"),
            Some(19)
        );
    }
}
