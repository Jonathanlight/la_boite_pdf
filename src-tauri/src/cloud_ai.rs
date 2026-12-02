//! Connecteurs d'IA en ligne (J10) : Anthropic (Claude), Google (Gemini),
//! OpenAI (ChatGPT), Alibaba (Qwen), Mistral, DeepSeek et tout service
//! compatible avec l'API OpenAI.
//!
//! C'est la seule exception voulue au « 100 % local ». Garde-fous :
//! - chaque fournisseur est désactivé par défaut, activé un par un ;
//! - les clés d'API vont dans le trousseau du système, ne reviennent
//!   jamais vers l'interface et ne sont jamais journalisées ;
//! - aucun envoi sans action explicite : l'interface montre d'abord le
//!   fournisseur, le modèle et le texte exact (`ai_preview`), puis
//!   l'utilisateur confirme (`ai_run`) ; le texte envoyé est celui qu'il a vu ;
//! - HTTPS obligatoire (sauf serveur sur cet ordinateur) ;
//! - la réponse est une proposition : rien n'est écrit dans un PDF sans
//!   une seconde action de l'utilisateur.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use parking_lot::Mutex;
use pdf_core::Error;
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::commands::{CmdError, CmdResult};

const KEYRING_SERVICE: &str = "com.jonathanlight.laboitepdf.ai";
/// Taille maximale d'un envoi (caractères), contre les erreurs coûteuses.
const MAX_TEXT: usize = 120_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderId {
    Anthropic,
    Gemini,
    Openai,
    Qwen,
    Mistral,
    Deepseek,
    Custom,
}

impl ProviderId {
    const ALL: [ProviderId; 7] = [
        ProviderId::Anthropic,
        ProviderId::Gemini,
        ProviderId::Openai,
        ProviderId::Qwen,
        ProviderId::Mistral,
        ProviderId::Deepseek,
        ProviderId::Custom,
    ];

    fn name(self) -> &'static str {
        match self {
            ProviderId::Anthropic => "Anthropic (Claude)",
            ProviderId::Gemini => "Google (Gemini)",
            ProviderId::Openai => "OpenAI (ChatGPT)",
            ProviderId::Qwen => "Alibaba (Qwen)",
            ProviderId::Mistral => "Mistral",
            ProviderId::Deepseek => "DeepSeek",
            ProviderId::Custom => "Compatible OpenAI",
        }
    }

    fn key_account(self) -> String {
        format!("{self:?}").to_lowercase()
    }

    /// Adresse de base de l'API (compatible OpenAI pour la plupart).
    fn base(self, custom: Option<&str>) -> String {
        match self {
            ProviderId::Anthropic => "https://api.anthropic.com/v1".into(),
            ProviderId::Gemini => "https://generativelanguage.googleapis.com/v1beta".into(),
            ProviderId::Openai => "https://api.openai.com/v1".into(),
            ProviderId::Qwen => "https://dashscope-intl.aliyuncs.com/compatible-mode/v1".into(),
            ProviderId::Mistral => "https://api.mistral.ai/v1".into(),
            ProviderId::Deepseek => "https://api.deepseek.com/v1".into(),
            ProviderId::Custom => custom.unwrap_or_default().trim_end_matches('/').to_owned(),
        }
    }

    /// Modèle proposé par défaut (modifiable) ; vide : à choisir.
    fn default_model(self) -> &'static str {
        match self {
            ProviderId::Anthropic => "claude-sonnet-5-5",
            _ => "",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ProviderConfig {
    pub enabled: bool,
    pub model: String,
    /// Fournisseur « compatible OpenAI » : adresse de base.
    pub base_url: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProviderStatus {
    pub id: ProviderId,
    pub name: &'static str,
    pub enabled: bool,
    /// Une clé est enregistrée (sa valeur n'est jamais renvoyée).
    pub has_key: bool,
    pub model: String,
    pub base_url: Option<String>,
    /// Domaine qui recevra le texte, affiché avant chaque envoi.
    pub host: String,
}

pub struct CloudAi {
    file: PathBuf,
    config: Mutex<std::collections::HashMap<ProviderId, ProviderConfig>>,
}

impl CloudAi {
    pub fn new(data_dir: &Path) -> Arc<Self> {
        let file = data_dir.join("ai-providers.json");
        let config = std::fs::read_to_string(&file)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        Arc::new(CloudAi {
            file,
            config: Mutex::new(config),
        })
    }

    fn get(&self, id: ProviderId) -> ProviderConfig {
        let mut c = self.config.lock().get(&id).cloned().unwrap_or_default();
        if c.model.is_empty() {
            c.model = id.default_model().into();
        }
        c
    }

    fn persist(&self) -> Result<(), Error> {
        let text = serde_json::to_string_pretty(&*self.config.lock())
            .map_err(|e| Error::Internal(e.to_string()))?;
        if let Some(dir) = self.file.parent() {
            std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
        }
        std::fs::write(&self.file, text).map_err(|e| Error::io(&self.file, e))
    }
}

fn entry(id: ProviderId) -> CmdResult<keyring::Entry> {
    keyring::Entry::new(KEYRING_SERVICE, &id.key_account())
        .map_err(|e| CmdError::new("vault_keyring", e.to_string()))
}

fn has_key(id: ProviderId) -> bool {
    entry(id).ok().is_some_and(|e| e.get_password().is_ok())
}

fn host_of(url: &str) -> String {
    url::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_owned))
        .unwrap_or_default()
}

/// HTTPS obligatoire, sauf vers cet ordinateur.
fn check_url(url: &str) -> CmdResult<()> {
    let u = url::Url::parse(url)
        .map_err(|_| CmdError::from(Error::InvalidOptions("adresse du service invalide".into())))?;
    let local = matches!(u.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    if u.scheme() == "https" || (u.scheme() == "http" && local) {
        Ok(())
    } else {
        Err(Error::InvalidOptions("HTTPS obligatoire pour un service en ligne".into()).into())
    }
}

#[tauri::command]
pub fn ai_providers(ai: State<'_, Arc<CloudAi>>) -> Vec<ProviderStatus> {
    ProviderId::ALL
        .iter()
        .map(|&id| {
            let c = ai.get(id);
            ProviderStatus {
                id,
                name: id.name(),
                enabled: c.enabled,
                has_key: has_key(id),
                model: c.model,
                base_url: c.base_url.clone(),
                host: host_of(&id.base(c.base_url.as_deref())),
            }
        })
        .collect()
}

#[tauri::command]
pub fn ai_configure(
    ai: State<'_, Arc<CloudAi>>,
    id: ProviderId,
    config: ProviderConfig,
) -> CmdResult<()> {
    if config.model.len() > 200
        || config
            .model
            .chars()
            .any(|c| c.is_control() || c.is_whitespace())
    {
        return Err(Error::InvalidOptions("nom de modèle invalide".into()).into());
    }
    if id == ProviderId::Custom {
        if let Some(u) = config.base_url.as_deref().filter(|u| !u.is_empty()) {
            check_url(u)?;
        }
    }
    ai.config.lock().insert(id, config);
    ai.persist()?;
    Ok(())
}

/// Enregistre la clé dans le trousseau ; elle n'est plus jamais lisible
/// depuis l'interface.
#[tauri::command]
pub fn ai_set_key(id: ProviderId, key: String) -> CmdResult<()> {
    let key = zeroize::Zeroizing::new(key);
    let k = key.trim();
    if k.is_empty() || k.len() > 512 || k.chars().any(char::is_control) {
        return Err(Error::InvalidOptions("clé d'API invalide".into()).into());
    }
    entry(id)?
        .set_password(k)
        .map_err(|e| CmdError::new("vault_keyring", e.to_string()))
}

#[tauri::command]
pub fn ai_forget_key(id: ProviderId) -> CmdResult<()> {
    match entry(id)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(CmdError::new("vault_keyring", e.to_string())),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Task {
    Improve,
    Correct,
    Rewrite,
    Draft,
    Summarize,
    Translate,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AiRequest {
    pub provider: ProviderId,
    pub task: Task,
    /// Consignes de l'utilisateur (ton, longueur, public…).
    #[serde(default)]
    pub instructions: String,
    /// Langue cible (traduction) ou de sortie.
    #[serde(default)]
    pub language: String,
    /// Texte exact envoyé (déjà montré à l'utilisateur).
    pub text: String,
}

fn system_prompt(r: &AiRequest) -> String {
    let lang = if r.language.trim().is_empty() {
        "the same language as the text".to_owned()
    } else {
        r.language.trim().to_owned()
    };
    let task = match r.task {
        Task::Improve => "Improve the clarity, flow and style of the text, keeping its meaning, facts and structure.",
        Task::Correct => "Correct spelling, grammar, punctuation and typography only. Change nothing else.",
        Task::Rewrite => "Rewrite the text according to the user's instructions, keeping all facts.",
        Task::Draft => "Write a new text from the user's instructions, using the provided text as source material only.",
        Task::Summarize => "Summarize the text faithfully, without adding facts.",
        Task::Translate => "Translate the text faithfully. Keep names, numbers and URLs.",
    };
    let paragraphs = "Keep the paragraph breaks of the input: one output paragraph per input paragraph, separated by a blank line, unless the task requires otherwise.";
    format!("{task} {paragraphs} Write in {lang}. Output only the resulting text, without any introduction or comment.")
}

fn user_prompt(r: &AiRequest) -> String {
    if r.instructions.trim().is_empty() {
        r.text.clone()
    } else {
        format!(
            "Instructions: {}\n\nText:\n{}",
            r.instructions.trim(),
            r.text
        )
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct AiPreview {
    pub provider: &'static str,
    pub host: String,
    pub model: String,
    pub system: String,
    pub user: String,
    pub characters: usize,
}

fn ready(ai: &CloudAi, id: ProviderId) -> CmdResult<(ProviderConfig, String)> {
    let c = ai.get(id);
    if !c.enabled {
        return Err(
            Error::InvalidOptions(format!("{} est désactivé (Préférences)", id.name())).into(),
        );
    }
    if c.model.trim().is_empty() {
        return Err(Error::InvalidOptions("choisissez un modèle".into()).into());
    }
    let base = id.base(c.base_url.as_deref());
    check_url(&base)?;
    Ok((c, base))
}

/// Ce qui partira, à montrer avant l'envoi (aucune connexion ici).
#[tauri::command]
pub fn ai_preview(ai: State<'_, Arc<CloudAi>>, request: AiRequest) -> CmdResult<AiPreview> {
    let (c, base) = ready(&ai, request.provider)?;
    Ok(AiPreview {
        provider: request.provider.name(),
        host: host_of(&base),
        model: c.model,
        system: system_prompt(&request),
        user: user_prompt(&request),
        characters: request.text.chars().count(),
    })
}

fn client() -> CmdResult<reqwest::Client> {
    // Fournisseur cryptographique de rustls (le même que le module de mise à jour).
    let _ = rustls::crypto::ring::default_provider().install_default();
    reqwest::Client::builder()
        .timeout(Duration::from_secs(300))
        .connect_timeout(Duration::from_secs(15))
        .user_agent(concat!("LaBoitePDF/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| CmdError::new("network", e.to_string()))
}

fn api_error(provider: ProviderId, status: reqwest::StatusCode, body: &str) -> CmdError {
    // Message du service (jamais la clé, qui n'est pas dans la réponse).
    let msg = serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|v| {
            v.pointer("/error/message")
                .or_else(|| v.pointer("/message"))
                .and_then(|m| m.as_str())
                .map(str::to_owned)
        })
        .unwrap_or_else(|| body.chars().take(300).collect());
    CmdError::new("network", format!("{} ({status}) : {msg}", provider.name()))
}

/// Envoie la requête (action explicite de l'utilisateur) et renvoie la
/// proposition de texte.
#[tauri::command]
pub async fn ai_run(ai: State<'_, Arc<CloudAi>>, request: AiRequest) -> CmdResult<String> {
    if request.text.trim().is_empty() || request.text.chars().count() > MAX_TEXT {
        return Err(Error::InvalidOptions(format!(
            "texte vide ou trop long ({MAX_TEXT} caractères au plus)"
        ))
        .into());
    }
    let (c, base) = ready(&ai, request.provider)?;
    let key = zeroize::Zeroizing::new(entry(request.provider)?.get_password().map_err(|_| {
        CmdError::from(Error::InvalidOptions(format!(
            "aucune clé d'API pour {}",
            request.provider.name()
        )))
    })?);
    call(request.provider, &c.model, &base, &key, &request).await
}

/// Appel au service ; `base` déjà vérifiée. Sépare la commande du réseau
/// (tests contre un faux serveur local).
async fn call(
    provider: ProviderId,
    model: &str,
    base: &str,
    key: &str,
    request: &AiRequest,
) -> CmdResult<String> {
    let (system, user) = (system_prompt(request), user_prompt(request));
    let http = client()?;
    let (url, body, rb) = match provider {
        ProviderId::Anthropic => {
            let url = format!("{base}/messages");
            let body = serde_json::json!({ "model": model, "max_tokens": 8192, "system": system, "messages": [{ "role": "user", "content": user }] });
            let rb = http
                .post(&url)
                .header("x-api-key", key)
                .header("anthropic-version", "2023-06-01");
            (url, body, rb)
        }
        ProviderId::Gemini => {
            let url = format!("{base}/models/{}:generateContent", model);
            let body = serde_json::json!({ "systemInstruction": { "parts": [{ "text": system }] }, "contents": [{ "role": "user", "parts": [{ "text": user }] }] });
            let rb = http.post(&url).header("x-goog-api-key", key);
            (url, body, rb)
        }
        _ => {
            let url = format!("{base}/chat/completions");
            let body = serde_json::json!({ "model": model, "messages": [{ "role": "system", "content": system }, { "role": "user", "content": user }] });
            let rb = http.post(&url).bearer_auth(key);
            (url, body, rb)
        }
    };
    // Journal : fournisseur et taille seulement (ni texte, ni clé).
    tracing::info!(provider = ?provider, characters = request.text.chars().count(), "envoi à un service d'IA en ligne");
    let _ = url;
    let resp = rb
        .json(&body)
        .send()
        .await
        .map_err(|e| CmdError::new("network", e.without_url().to_string()))?;
    let status = resp.status();
    let text = resp
        .text()
        .await
        .map_err(|e| CmdError::new("network", e.without_url().to_string()))?;
    if !status.is_success() {
        return Err(api_error(provider, status, &text));
    }
    let v: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| CmdError::new("network", e.to_string()))?;
    let out = match provider {
        ProviderId::Anthropic => v
            .pointer("/content")
            .and_then(|c| c.as_array())
            .map(|parts| {
                parts
                    .iter()
                    .filter_map(|p| p.get("text").and_then(|t| t.as_str()))
                    .collect::<String>()
            }),
        ProviderId::Gemini => v
            .pointer("/candidates/0/content/parts")
            .and_then(|c| c.as_array())
            .map(|parts| {
                parts
                    .iter()
                    .filter_map(|p| p.get("text").and_then(|t| t.as_str()))
                    .collect::<String>()
            }),
        _ => v
            .pointer("/choices/0/message/content")
            .and_then(|t| t.as_str())
            .map(str::to_owned),
    };
    out.map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| CmdError::new("network", "réponse vide du service".into()))
}

/// Même tâche avec le modèle local (Ollama), si l'intelligence locale est
/// activée : rien ne quitte l'ordinateur.
#[tauri::command]
pub async fn ai_run_local(
    prefs: State<'_, Arc<crate::prefs::PrefsState>>,
    model: String,
    request: AiRequest,
) -> CmdResult<String> {
    if !prefs.get().intelligence {
        return Err(Error::InvalidOptions(
            "intelligence locale désactivée dans les préférences".into(),
        )
        .into());
    }
    if request.text.trim().is_empty() || request.text.chars().count() > MAX_TEXT {
        return Err(Error::InvalidOptions("texte vide ou trop long".into()).into());
    }
    let (system, user) = (system_prompt(&request), user_prompt(&request));
    tauri::async_runtime::spawn_blocking(move || {
        pdf_core::llm::generate(
            pdf_core::llm::DEFAULT_PORT,
            &model,
            &system,
            &user,
            &pdf_core::progress::CancelToken::new(),
        )
    })
    .await
    .map_err(|e| CmdError::new("internal", e.to_string()))?
    .map_err(CmdError::from)
}

/// Modèles proposés par le service (connexion sur demande explicite).
#[tauri::command]
pub async fn ai_models(ai: State<'_, Arc<CloudAi>>, id: ProviderId) -> CmdResult<Vec<String>> {
    let c = ai.get(id);
    let base = id.base(c.base_url.as_deref());
    check_url(&base)?;
    let key = zeroize::Zeroizing::new(entry(id)?.get_password().map_err(|_| {
        CmdError::from(Error::InvalidOptions(format!(
            "aucune clé d'API pour {}",
            id.name()
        )))
    })?);
    let http = client()?;
    let rb = match id {
        ProviderId::Anthropic => http
            .get(format!("{base}/models"))
            .header("x-api-key", key.as_str())
            .header("anthropic-version", "2023-06-01"),
        ProviderId::Gemini => http
            .get(format!("{base}/models"))
            .header("x-goog-api-key", key.as_str()),
        _ => http.get(format!("{base}/models")).bearer_auth(key.as_str()),
    };
    let resp = rb
        .send()
        .await
        .map_err(|e| CmdError::new("network", e.without_url().to_string()))?;
    let status = resp.status();
    let text = resp
        .text()
        .await
        .map_err(|e| CmdError::new("network", e.without_url().to_string()))?;
    if !status.is_success() {
        return Err(api_error(id, status, &text));
    }
    let v: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| CmdError::new("network", e.to_string()))?;
    let list = v
        .get("data")
        .or_else(|| v.get("models"))
        .and_then(|d| d.as_array())
        .cloned()
        .unwrap_or_default();
    let mut names: Vec<String> = list
        .iter()
        .filter_map(|m| {
            m.get("id")
                .or_else(|| m.get("name"))
                .and_then(|n| n.as_str())
        })
        .map(|n| n.trim_start_matches("models/").to_owned())
        .collect();
    names.sort();
    Ok(names)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};

    /// Faux service : vérifie l'en-tête d'authentification attendu et
    /// renvoie `answer` ; capture la requête.
    fn fake(answer: &'static str, auth: &'static str) -> (String, Arc<Mutex<String>>) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let seen = Arc::new(Mutex::new(String::new()));
        let sink = Arc::clone(&seen);
        std::thread::spawn(move || {
            let (s, _) = l.accept().unwrap();
            let mut r = BufReader::new(s.try_clone().unwrap());
            let (mut len, mut head) = (0usize, String::new());
            loop {
                let mut line = String::new();
                r.read_line(&mut line).unwrap();
                if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    len = v.trim().parse().unwrap();
                }
                head.push_str(&line);
                if line == "\r\n" {
                    break;
                }
            }
            let mut body = vec![0; len];
            r.read_exact(&mut body).unwrap();
            *sink.lock() = format!("{head}{}", String::from_utf8_lossy(&body));
            let ok = head.to_ascii_lowercase().contains(auth);
            let (status, out) = if ok {
                ("200 OK", answer)
            } else {
                ("401 Unauthorized", r#"{"error":{"message":"bad key"}}"#)
            };
            let mut s = s;
            s.write_all(format!("HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{out}", out.len()).as_bytes()).unwrap();
        });
        (format!("http://127.0.0.1:{port}/v1"), seen)
    }

    #[test]
    fn the_three_api_formats() {
        let rt = tauri::async_runtime::block_on;
        let r = AiRequest {
            provider: ProviderId::Custom,
            task: Task::Correct,
            instructions: String::new(),
            language: String::new(),
            text: "Bonjour, sa va ?".into(),
        };

        let (base, seen) = fake(
            r#"{"choices":[{"message":{"content":"Bonjour, ça va ?"}}]}"#,
            "authorization: bearer sk-test",
        );
        assert_eq!(
            rt(call(ProviderId::Openai, "m", &base, "sk-test", &r)).unwrap(),
            "Bonjour, ça va ?"
        );
        let req = seen.lock().clone();
        assert!(
            req.starts_with("POST /v1/chat/completions") && req.contains("Bonjour, sa va ?"),
            "{req}"
        );

        let (base, _) = fake(
            r#"{"content":[{"type":"text","text":"Corrigé."}]}"#,
            "x-api-key: ant-key",
        );
        assert_eq!(
            rt(call(
                ProviderId::Anthropic,
                "claude-sonnet-5-5",
                &base,
                "ant-key",
                &r
            ))
            .unwrap(),
            "Corrigé."
        );

        let (base, seen) = fake(
            r#"{"candidates":[{"content":{"parts":[{"text":"Gem"},{"text":"ini"}]}}]}"#,
            "x-goog-api-key: g-key",
        );
        assert_eq!(
            rt(call(ProviderId::Gemini, "gemini-x", &base, "g-key", &r)).unwrap(),
            "Gemini"
        );
        assert!(seen
            .lock()
            .starts_with("POST /v1/models/gemini-x:generateContent"));

        // Clé refusée : message du service, sans la clé.
        let (base, _) = fake("{}", "x-api-key: autre");
        let err = rt(call(ProviderId::Anthropic, "m", &base, "secret-123", &r)).unwrap_err();
        let msg = serde_json::to_string(&err).unwrap();
        assert!(
            msg.contains("bad key") && !msg.contains("secret-123"),
            "{msg}"
        );
    }

    fn req(task: Task, instructions: &str) -> AiRequest {
        AiRequest {
            provider: ProviderId::Openai,
            task,
            instructions: instructions.into(),
            language: String::new(),
            text: "Bonjour.".into(),
        }
    }

    #[test]
    fn prompts_and_urls() {
        assert!(system_prompt(&req(Task::Correct, "")).contains("Change nothing else"));
        assert_eq!(user_prompt(&req(Task::Rewrite, "")), "Bonjour.");
        assert!(
            user_prompt(&req(Task::Rewrite, "plus court")).starts_with("Instructions: plus court")
        );
        assert!(check_url("https://api.example.com/v1").is_ok());
        assert!(check_url("http://localhost:8080/v1").is_ok());
        assert!(
            check_url("http://api.example.com/v1").is_err(),
            "HTTP en clair refusé"
        );
        assert_eq!(host_of(&ProviderId::Mistral.base(None)), "api.mistral.ai");
        assert_eq!(
            ProviderId::Custom.base(Some("https://llm.local:8443/v1/")),
            "https://llm.local:8443/v1"
        );
    }
}
