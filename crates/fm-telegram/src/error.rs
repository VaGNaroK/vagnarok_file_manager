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
                if rpc.name == "FLOOD_WAIT" || rpc.name == "SLOWMODE_WAIT" {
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
            other => Self::Rpc(other.to_string()),
        }
    }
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
}
