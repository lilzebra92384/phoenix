//! Backs the userscript's GM_xmlhttpRequest (Vencord uses it for CORS-free
//! requests, e.g. loading online themes and some plugins).

use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, io::Read, net::IpAddr, time::Duration};
use url::{Host, Url};

#[derive(Deserialize)]
pub struct HttpReq {
    pub method: String,
    pub url: String,
    #[serde(default)]
    pub headers: HashMap<String, String>,
    #[serde(default)]
    pub body: Option<String>,
}

#[derive(Serialize)]
pub struct HttpResp {
    pub status: u16,
    pub status_text: String,
    pub headers: String,
    pub final_url: String,
    pub content_type: String,
    pub body_b64: String,
}

/// Don't let web content poke at your own machine or LAN through this bridge.
fn is_blocked(url: &Url) -> bool {
    if !matches!(url.scheme(), "http" | "https") {
        return true;
    }
    let ip = match url.host() {
        Some(Host::Domain(d)) => {
            let d = d.to_ascii_lowercase();
            return d == "localhost" || d.ends_with(".localhost") || d.ends_with(".local");
        }
        Some(Host::Ipv4(v4)) => IpAddr::V4(v4),
        Some(Host::Ipv6(v6)) => IpAddr::V6(v6),
        None => return true,
    };
    match ip {
        IpAddr::V4(v4) => {
            v4.is_loopback() || v4.is_private() || v4.is_link_local() || v4.is_unspecified()
        }
        IpAddr::V6(v6) => v6.is_loopback() || v6.is_unspecified(),
    }
}

pub fn perform(req: HttpReq) -> Result<HttpResp, String> {
    let url = Url::parse(&req.url).map_err(|e| e.to_string())?;
    if is_blocked(&url) {
        return Err("blocked by Phoenix".into());
    }

    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(30))
        .build();
    let mut r = agent.request(&req.method.to_uppercase(), url.as_str());
    for (k, v) in &req.headers {
        r = r.set(k, v);
    }
    let result = match &req.body {
        Some(b) => r.send_string(b),
        None => r.call(),
    };
    let res = match result {
        Ok(res) => res,
        Err(ureq::Error::Status(_, res)) => res, // 4xx/5xx still return a body
        Err(e) => return Err(e.to_string()),
    };

    let status = res.status();
    let status_text = res.status_text().to_string();
    let final_url = res.get_url().to_string();
    let content_type = res.header("content-type").unwrap_or("").to_string();
    let headers = res
        .headers_names()
        .iter()
        .filter_map(|n| res.header(n).map(|v| format!("{n}: {v}")))
        .collect::<Vec<_>>()
        .join("\r\n");

    let mut buf = Vec::new();
    res.into_reader()
        .take(50 * 1024 * 1024)
        .read_to_end(&mut buf)
        .map_err(|e| e.to_string())?;

    Ok(HttpResp {
        status,
        status_text,
        headers,
        final_url,
        content_type,
        body_b64: STANDARD.encode(buf),
    })
}
