use std::sync::Arc;

use base64::Engine as _;
use grammers_client::Client;
use grammers_client::client::{LoginToken, PasswordToken, SignInError};
use grammers_mtsender::{ConnectionParams, SenderPool, SenderPoolHandle};
use grammers_session::Session;
use grammers_tl_types as tl;
use qrcode::QrCode;
use tokio::task::JoinHandle;

use crate::error::TelegramError;
use crate::session_store::{EncryptedFileSession, TelegramStoragePaths};
use crate::types::{QrLoginPayload, TelegramAccountInfo, TelegramCredentials, TelegramProxyConfig};

/// Resultado de uma tentativa de login (código SMS/app ou QR).
#[derive(Debug, Clone)]
pub enum AuthOutcome {
    Authorized(TelegramAccountInfo),
    PasswordRequired { hint: Option<String> },
    Pending,
}

/// Conexão MTProto ativa com o Telegram (mantida em background fora da thread de UI).
pub struct TelegramConnection {
    pub client: Client,
    pub session: Arc<EncryptedFileSession>,
    pub credentials: TelegramCredentials,
    pub paths: TelegramStoragePaths,
    pool_handle: SenderPoolHandle,
    runner_task: JoinHandle<()>,
    pending_login_token: Option<LoginToken>,
    pending_password_token: Option<PasswordToken>,
}

impl TelegramConnection {
    /// Abre o `SenderPool` MTProto 2.0 com as credenciais, proxy SOCKS5 opcional e sessão cifrada.
    pub fn connect(
        credentials: TelegramCredentials,
        proxy: &TelegramProxyConfig,
        paths: TelegramStoragePaths,
    ) -> Result<Self, TelegramError> {
        credentials
            .validate()
            .map_err(TelegramError::InvalidCredentials)?;
        proxy
            .validate()
            .map_err(TelegramError::InvalidCredentials)?;
        let session = Arc::new(EncryptedFileSession::load_or_create(paths.clone())?);
        let mut params = ConnectionParams {
            device_model: "Vagnarok File Manager".to_owned(),
            app_version: env!("CARGO_PKG_VERSION").to_owned(),
            ..ConnectionParams::default()
        };
        if let Some(proxy_url) = proxy.effective_url() {
            params.proxy_url = Some(proxy_url.to_owned());
        }
        let pool = SenderPool::with_configuration(Arc::clone(&session), credentials.api_id, params);
        let pool_handle = pool.handle.thin.clone();
        let client = Client::new(pool.handle);
        let runner_task = tokio::spawn(pool.runner.run());

        Ok(Self {
            client,
            session,
            credentials,
            paths,
            pool_handle,
            runner_task,
            pending_login_token: None,
            pending_password_token: None,
        })
    }

    /// Verifica se a sessão atual já está autorizada e retorna os dados da conta.
    pub async fn check_authorized(&self) -> Result<Option<TelegramAccountInfo>, TelegramError> {
        let authorized = self
            .client
            .is_authorized()
            .await
            .map_err(TelegramError::from_invocation)?;
        if !authorized {
            return Ok(None);
        }
        let me = self
            .client
            .get_me()
            .await
            .map_err(TelegramError::from_invocation)?;
        let _ = self.session.persist();
        Ok(Some(user_to_account_info(&me)))
    }

    /// Solicita envio de código de login para o número de telefone informado (`+55...`).
    pub async fn request_phone_code(&mut self, phone: &str) -> Result<(), TelegramError> {
        let trimmed = phone.trim();
        if trimmed.len() < 6 {
            return Err(TelegramError::InvalidCredentials(
                "informe um número de telefone completo com código do país (ex.: +5511999999999)"
                    .to_owned(),
            ));
        }
        let token = self
            .client
            .request_login_code(trimmed, &self.credentials.api_hash)
            .await
            .map_err(TelegramError::from_invocation)?;
        self.pending_login_token = Some(token);
        self.pending_password_token = None;
        Ok(())
    }

    /// Conclui o login por telefone usando o código recebido no Telegram/SMS.
    pub async fn submit_phone_code(&mut self, code: &str) -> Result<AuthOutcome, TelegramError> {
        let token = self
            .pending_login_token
            .as_ref()
            .ok_or(TelegramError::InvalidCode)?;
        match self.client.sign_in(token, code.trim()).await {
            Ok(user) => {
                self.pending_login_token = None;
                self.pending_password_token = None;
                self.session.persist()?;
                Ok(AuthOutcome::Authorized(user_to_account_info(&user)))
            }
            Err(SignInError::PasswordRequired(pw_token)) => {
                let hint = pw_token.hint().map(str::to_owned);
                self.pending_password_token = Some(pw_token);
                Ok(AuthOutcome::PasswordRequired { hint })
            }
            Err(SignInError::InvalidCode) => Err(TelegramError::InvalidCode),
            Err(SignInError::InvalidPassword(pw_token)) => {
                self.pending_password_token = Some(pw_token);
                Err(TelegramError::InvalidPassword)
            }
            Err(SignInError::SignUpRequired) => Err(TelegramError::Rpc(
                "esta conta ainda não está cadastrada no Telegram; crie-a no app oficial primeiro"
                    .to_owned(),
            )),
            Err(SignInError::Other(err)) => Err(TelegramError::from_invocation(err)),
        }
    }

    /// Conclui verificação em duas etapas (2FA) após login por telefone ou QR Code.
    pub async fn submit_2fa_password(
        &mut self,
        password: &str,
    ) -> Result<TelegramAccountInfo, TelegramError> {
        if let Some(pw_token) = self.pending_password_token.take() {
            match self
                .client
                .check_password(pw_token, password.as_bytes())
                .await
            {
                Ok(user) => {
                    self.pending_login_token = None;
                    self.session.persist()?;
                    return Ok(user_to_account_info(&user));
                }
                Err(SignInError::InvalidPassword(retry_token)) => {
                    self.pending_password_token = Some(retry_token);
                    return Err(TelegramError::InvalidPassword);
                }
                Err(SignInError::PasswordRequired(next)) => {
                    let hint = next.hint().map(str::to_owned);
                    self.pending_password_token = Some(next);
                    return Err(TelegramError::PasswordRequired { hint });
                }
                Err(SignInError::Other(err)) => return Err(TelegramError::from_invocation(err)),
                Err(_) => return Err(TelegramError::InvalidPassword),
            }
        }

        // Fallback para fluxo 2FA originado de QR Code: busca parâmetros `account.getPassword`
        // e conclui com SRP via `grammers_crypto::two_factor_auth::calculate_2fa` ou `check_password`.
        let raw_pw = self
            .client
            .invoke(&tl::functions::account::GetPassword {})
            .await
            .map_err(TelegramError::from_invocation)?;
        let tl::enums::account::Password::Password(pw) = raw_pw;
        let check = build_srp_password_check(&pw, password.as_bytes())?;
        let auth = self
            .client
            .invoke(&tl::functions::auth::CheckPassword { password: check })
            .await
            .map_err(TelegramError::from_invocation)?;
        match auth {
            tl::enums::auth::Authorization::Authorization(a) => {
                let info = tl_user_to_account_info(&a.user);
                self.session.persist()?;
                Ok(info)
            }
            tl::enums::auth::Authorization::SignUpRequired(_) => Err(TelegramError::Rpc(
                "conta não registrada no Telegram".to_owned(),
            )),
        }
    }

    /// Solicita um novo token QR (`auth.exportLoginToken`) e gera a matriz QR nativa para o Iced.
    pub async fn poll_or_export_qr(
        &mut self,
    ) -> Result<Result<AuthOutcome, QrLoginPayload>, TelegramError> {
        let req = tl::functions::auth::ExportLoginToken {
            api_id: self.credentials.api_id,
            api_hash: self.credentials.api_hash.clone(),
            except_ids: vec![],
        };
        let resp = match self.client.invoke(&req).await {
            Ok(r) => r,
            Err(err) => {
                let mapped = TelegramError::from_invocation(err);
                if matches!(mapped, TelegramError::PasswordRequired { .. }) {
                    let hint = self.fetch_2fa_hint().await;
                    return Ok(Ok(AuthOutcome::PasswordRequired { hint }));
                }
                return Err(mapped);
            }
        };

        match resp {
            tl::enums::auth::LoginToken::Token(tok) => {
                let payload = build_qr_payload(&tok.token, i64::from(tok.expires))?;
                Ok(Err(payload))
            }
            tl::enums::auth::LoginToken::MigrateTo(mig) => {
                let _ = self.session.set_home_dc_id(mig.dc_id).await;
                let imported = match self
                    .client
                    .invoke_in_dc(
                        mig.dc_id,
                        &tl::functions::auth::ImportLoginToken { token: mig.token },
                    )
                    .await
                {
                    Ok(r) => r,
                    Err(err) => {
                        let mapped = TelegramError::from_invocation(err);
                        if matches!(mapped, TelegramError::PasswordRequired { .. }) {
                            let hint = self.fetch_2fa_hint().await;
                            return Ok(Ok(AuthOutcome::PasswordRequired { hint }));
                        }
                        return Err(mapped);
                    }
                };
                match imported {
                    tl::enums::auth::LoginToken::Success(succ) => {
                        self.handle_qr_success(succ.authorization).await.map(Ok)
                    }
                    tl::enums::auth::LoginToken::Token(tok) => {
                        let payload = build_qr_payload(&tok.token, i64::from(tok.expires))?;
                        Ok(Err(payload))
                    }
                    tl::enums::auth::LoginToken::MigrateTo(_) => Ok(Ok(AuthOutcome::Pending)),
                }
            }
            tl::enums::auth::LoginToken::Success(succ) => {
                self.handle_qr_success(succ.authorization).await.map(Ok)
            }
        }
    }

    async fn handle_qr_success(
        &self,
        auth: tl::enums::auth::Authorization,
    ) -> Result<AuthOutcome, TelegramError> {
        match auth {
            tl::enums::auth::Authorization::Authorization(a) => {
                let info = tl_user_to_account_info(&a.user);
                self.session.persist()?;
                Ok(AuthOutcome::Authorized(info))
            }
            tl::enums::auth::Authorization::SignUpRequired(_) => Err(TelegramError::Rpc(
                "conta não registrada no Telegram".to_owned(),
            )),
        }
    }

    async fn fetch_2fa_hint(&self) -> Option<String> {
        let Ok(tl::enums::account::Password::Password(pw)) = self
            .client
            .invoke(&tl::functions::account::GetPassword {})
            .await
        else {
            return None;
        };
        pw.hint
    }

    /// Encerra a sessão no Telegram e limpa o arquivo local de sessão.
    pub async fn sign_out(&mut self) -> Result<(), TelegramError> {
        let _ = self.client.sign_out().await;
        self.pending_login_token = None;
        self.pending_password_token = None;
        self.session.reset()?;
        Ok(())
    }

    /// Encerra graciosamente o `SenderPoolRunner`.
    pub fn shutdown(self) {
        self.pool_handle.quit();
        self.runner_task.abort();
    }
}

impl Drop for TelegramConnection {
    fn drop(&mut self) {
        self.pool_handle.quit();
        self.runner_task.abort();
    }
}

/// Constrói a matriz QR (`tg://login?token=...`) em 100% Rust puro.
pub fn build_qr_payload(token: &[u8], expires_at: i64) -> Result<QrLoginPayload, TelegramError> {
    let encoded = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(token);
    let url = format!("tg://login?token={encoded}");
    let code = QrCode::new(url.as_bytes())
        .map_err(|e| TelegramError::Crypto(format!("falha ao gerar QR Code: {e}")))?;
    let width = code.width();
    let modules = code
        .to_colors()
        .into_iter()
        .map(|c| c == qrcode::Color::Dark)
        .collect();
    Ok(QrLoginPayload {
        url,
        width,
        modules,
        expires_at,
    })
}

fn build_srp_password_check(
    pw: &tl::types::account::Password,
    password: &[u8],
) -> Result<tl::enums::InputCheckPasswordSrp, TelegramError> {
    let Some(srp_id) = pw.srp_id else {
        return Err(TelegramError::InvalidPassword);
    };
    let Some(ref srp_b) = pw.srp_b else {
        return Err(TelegramError::InvalidPassword);
    };
    let Some(tl::enums::PasswordKdfAlgo::Sha256Sha256Pbkdf2Hmacsha512iter100000Sha256ModPow(
        ref algo,
    )) = pw.current_algo
    else {
        return Err(TelegramError::Crypto(
            "algoritmo 2FA não suportado".to_owned(),
        ));
    };

    let mut random = [0u8; 256];
    rand::RngCore::fill_bytes(&mut rand::rng(), &mut random);

    let (m1_bytes, g_a_bytes) = grammers_crypto::two_factor_auth::calculate_2fa(
        &algo.salt1,
        &algo.salt2,
        &algo.p,
        &algo.g,
        srp_b.clone(),
        random.to_vec(),
        password,
    );

    Ok(tl::enums::InputCheckPasswordSrp::Srp(
        tl::types::InputCheckPasswordSrp {
            srp_id,
            a: g_a_bytes.to_vec(),
            m1: m1_bytes.to_vec(),
        },
    ))
}

fn user_to_account_info(user: &grammers_client::peer::User) -> TelegramAccountInfo {
    let is_premium = matches!(user.raw, tl::enums::User::User(ref u) if u.premium);
    TelegramAccountInfo {
        user_id: user.id().bare_id_unchecked(),
        first_name: user.first_name().unwrap_or("Telegram").to_owned(),
        last_name: user.last_name().map(str::to_owned),
        username: user.username().map(str::to_owned),
        phone: user.phone().map(str::to_owned),
        is_premium,
    }
}

fn tl_user_to_account_info(user: &tl::enums::User) -> TelegramAccountInfo {
    match user {
        tl::enums::User::User(u) => TelegramAccountInfo {
            user_id: u.id,
            first_name: u
                .first_name
                .clone()
                .unwrap_or_else(|| "Telegram".to_owned()),
            last_name: u.last_name.clone(),
            username: u.username.clone(),
            phone: u.phone.clone(),
            is_premium: u.premium,
        },
        tl::enums::User::Empty(e) => TelegramAccountInfo {
            user_id: e.id,
            first_name: "Telegram".to_owned(),
            last_name: None,
            username: None,
            phone: None,
            is_premium: false,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_valid_qr_login_matrix() {
        let payload = build_qr_payload(&[1, 2, 3, 4, 5, 6, 7, 8], 1_800_000_000).expect("qr");
        assert!(payload.url.starts_with("tg://login?token="));
        assert!(payload.width >= 21);
        assert_eq!(payload.modules.len(), payload.width * payload.width);
    }
}
