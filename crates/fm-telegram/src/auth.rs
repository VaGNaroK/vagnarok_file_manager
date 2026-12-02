use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use grammers_client::Client;
use grammers_client::client::{LoginToken, PasswordToken, SignInError};
use grammers_mtsender::{ConnectionParams, SenderPool, SenderPoolHandle};
use grammers_session::Session;
use grammers_session::types::{PeerAuth, PeerInfo, UpdateState, UpdatesState};
use grammers_session::updates::UpdatesLike;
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
    updates_task: JoinHandle<()>,
    qr_login_notified: Arc<AtomicBool>,
    active_qr: Option<(QrLoginPayload, Instant)>,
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

        // Drena o canal de updates MTProto para capturar `Update::LoginToken` instantaneamente
        // quando o usuário escaneia o QR Code no celular, sem perder eventos nem bloquear o pool.
        let qr_login_notified = Arc::new(AtomicBool::new(false));
        let notified_flag = Arc::clone(&qr_login_notified);
        let mut updates_rx = pool.updates;
        let updates_task = tokio::spawn(async move {
            while let Some(update) = updates_rx.recv().await {
                if updates_contains_login_token(&update) {
                    notified_flag.store(true, Ordering::Release);
                }
            }
        });

        Ok(Self {
            client,
            session,
            credentials,
            paths,
            pool_handle,
            runner_task,
            updates_task,
            qr_login_notified,
            active_qr: None,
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
        let pw_token = match self.pending_password_token.take() {
            Some(tok) => tok,
            None => self.fetch_password_token().await?,
        };

        match self
            .client
            .check_password(pw_token, password.as_bytes())
            .await
        {
            Ok(user) => {
                self.active_qr = None;
                self.pending_login_token = None;
                self.pending_password_token = None;
                self.session.persist()?;
                Ok(user_to_account_info(&user))
            }
            Err(SignInError::InvalidPassword(retry_token)) => {
                self.pending_password_token = Some(retry_token);
                Err(TelegramError::InvalidPassword)
            }
            Err(SignInError::PasswordRequired(next)) => {
                let hint = next.hint().map(str::to_owned);
                self.pending_password_token = Some(next);
                Err(TelegramError::PasswordRequired { hint })
            }
            Err(SignInError::Other(err)) => Err(TelegramError::from_invocation(err)),
            Err(_) => Err(TelegramError::InvalidPassword),
        }
    }

    /// Solicita/verifica o login por QR Code (`auth.exportLoginToken` + `Update::LoginToken`).
    ///
    /// Mantém o QR estável até receber `Update::LoginToken` do Telegram ou até ~3s antes da
    /// expiração (~27s), evitando rotação prematura do código enquanto o usuário escaneia.
    pub async fn poll_or_export_qr(
        &mut self,
        need_payload: bool,
    ) -> Result<Result<AuthOutcome, QrLoginPayload>, TelegramError> {
        let notified = self.qr_login_notified.swap(false, Ordering::AcqRel);
        if !notified
            && let Some((payload, refresh_at)) = &self.active_qr
            && Instant::now() < *refresh_at
        {
            return if need_payload {
                Ok(Err(payload.clone()))
            } else {
                Ok(Ok(AuthOutcome::Pending))
            };
        }

        self.active_qr = None;
        match self.export_or_import_qr_once().await {
            Ok(outcome) => Ok(outcome),
            Err(TelegramError::QrExpired) => {
                // Token expirou durante o scan/migração: gera um novo QR limpo imediatamente.
                self.active_qr = None;
                self.export_or_import_qr_once().await
            }
            Err(err) => Err(err),
        }
    }

    async fn export_or_import_qr_once(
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
                    return self.prepare_2fa_after_qr().await.map(Ok);
                }
                return Err(mapped);
            }
        };

        match resp {
            tl::enums::auth::LoginToken::Token(tok) => {
                let expires_at = i64::from(tok.expires);
                let payload = build_qr_payload(&tok.token, expires_at)?;
                let refresh_at = compute_qr_refresh_instant(expires_at);
                self.active_qr = Some((payload.clone(), refresh_at));
                Ok(Err(payload))
            }
            tl::enums::auth::LoginToken::MigrateTo(mig) => {
                let old_dc_id = self.session.home_dc_id().unwrap_or(2);
                if old_dc_id != mig.dc_id {
                    self.pool_handle.disconnect_from_dc(old_dc_id);
                    let _ = self.session.set_home_dc_id(mig.dc_id).await;
                    let _ = self.session.persist();
                }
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
                            return self.prepare_2fa_after_qr().await.map(Ok);
                        }
                        return Err(mapped);
                    }
                };
                match imported {
                    tl::enums::auth::LoginToken::Success(succ) => {
                        self.handle_qr_success(succ.authorization).await.map(Ok)
                    }
                    tl::enums::auth::LoginToken::Token(tok) => {
                        let expires_at = i64::from(tok.expires);
                        let payload = build_qr_payload(&tok.token, expires_at)?;
                        let refresh_at = compute_qr_refresh_instant(expires_at);
                        self.active_qr = Some((payload.clone(), refresh_at));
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
        &mut self,
        auth: tl::enums::auth::Authorization,
    ) -> Result<AuthOutcome, TelegramError> {
        match auth {
            tl::enums::auth::Authorization::Authorization(a) => {
                self.active_qr = None;
                self.pending_login_token = None;
                self.pending_password_token = None;
                if let tl::enums::User::User(ref u) = a.user {
                    let _ = self
                        .session
                        .cache_peer(PeerInfo::User {
                            id: u.id,
                            auth: u.access_hash.map(PeerAuth::from_hash),
                            bot: Some(u.bot),
                            is_self: Some(true),
                        })
                        .await;
                }
                if let Ok(tl::enums::updates::State::State(state)) = self
                    .client
                    .invoke(&tl::functions::updates::GetState {})
                    .await
                {
                    let _ = self
                        .session
                        .set_update_state(UpdateState::All(UpdatesState {
                            pts: state.pts,
                            qts: state.qts,
                            date: state.date,
                            seq: state.seq,
                            channels: Vec::new(),
                        }))
                        .await;
                }
                let info = tl_user_to_account_info(&a.user);
                self.session.persist()?;
                Ok(AuthOutcome::Authorized(info))
            }
            tl::enums::auth::Authorization::SignUpRequired(_) => Err(TelegramError::Rpc(
                "conta não registrada no Telegram".to_owned(),
            )),
        }
    }

    async fn prepare_2fa_after_qr(&mut self) -> Result<AuthOutcome, TelegramError> {
        self.active_qr = None;
        let pw_token = self.fetch_password_token().await?;
        let hint = pw_token.hint().map(str::to_owned);
        self.pending_password_token = Some(pw_token);
        Ok(AuthOutcome::PasswordRequired { hint })
    }

    async fn fetch_password_token(&self) -> Result<PasswordToken, TelegramError> {
        let raw_pw = self
            .client
            .invoke(&tl::functions::account::GetPassword {})
            .await
            .map_err(TelegramError::from_invocation)?;
        let tl::enums::account::Password::Password(pw) = raw_pw;
        if pw.srp_id.is_none() || pw.srp_b.is_none() || pw.current_algo.is_none() {
            return Err(TelegramError::Crypto(
                "parâmetros 2FA ausentes na resposta do Telegram".to_owned(),
            ));
        }
        Ok(PasswordToken::new(pw))
    }

    /// Encerra a sessão no Telegram e limpa o arquivo local de sessão.
    pub async fn sign_out(&mut self) -> Result<(), TelegramError> {
        let _ = self.client.sign_out().await;
        self.active_qr = None;
        self.qr_login_notified.store(false, Ordering::Release);
        self.pending_login_token = None;
        self.pending_password_token = None;
        self.session.reset()?;
        Ok(())
    }

    /// Encerra graciosamente o `SenderPoolRunner`.
    pub fn shutdown(self) {
        self.pool_handle.quit();
        self.runner_task.abort();
        self.updates_task.abort();
    }
}

impl Drop for TelegramConnection {
    fn drop(&mut self) {
        self.pool_handle.quit();
        self.runner_task.abort();
        self.updates_task.abort();
    }
}

fn updates_contains_login_token(update: &UpdatesLike) -> bool {
    let UpdatesLike::Updates(updates) = update else {
        return false;
    };
    match updates {
        tl::enums::Updates::UpdateShort(short) => {
            matches!(short.update, tl::enums::Update::LoginToken)
        }
        tl::enums::Updates::Updates(batch) => batch
            .updates
            .iter()
            .any(|u| matches!(u, tl::enums::Update::LoginToken)),
        tl::enums::Updates::Combined(batch) => batch
            .updates
            .iter()
            .any(|u| matches!(u, tl::enums::Update::LoginToken)),
        _ => false,
    }
}

fn compute_qr_refresh_instant(expires_at: i64) -> Instant {
    let now_unix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let remaining = expires_at.saturating_sub(now_unix);
    let wait_secs = if (10..=60).contains(&remaining) {
        (remaining - 3).max(5) as u64
    } else {
        // Proteção contra relógio local dessincronizado: renova a cada 25s.
        25
    };
    Instant::now() + Duration::from_secs(wait_secs)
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

    #[test]
    fn detects_update_login_token_in_short_and_batch_updates() {
        let short = UpdatesLike::Updates(tl::enums::Updates::UpdateShort(tl::types::UpdateShort {
            update: tl::enums::Update::LoginToken,
            date: 1_700_000_000,
        }));
        assert!(updates_contains_login_token(&short));

        let batch = UpdatesLike::Updates(tl::enums::Updates::Updates(tl::types::Updates {
            updates: vec![tl::enums::Update::LoginToken],
            users: vec![],
            chats: vec![],
            date: 1_700_000_000,
            seq: 0,
        }));
        assert!(updates_contains_login_token(&batch));

        let empty = UpdatesLike::Updates(tl::enums::Updates::TooLong);
        assert!(!updates_contains_login_token(&empty));
    }
}
