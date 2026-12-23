use crate::config::StorageConfig;
use anyhow::{ensure, Context, Result};
use reqwest::{redirect, Client, Url};
use std::{net::IpAddr, time::Duration};
use tempfile::TempPath;
use tokio::{io::AsyncWriteExt, net::lookup_host};

fn public_ip(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(ip) => {
            let [a, b, c, _] = ip.octets();
            !(ip.is_private()
                || ip.is_loopback()
                || ip.is_link_local()
                || ip.is_documentation()
                || a == 0
                || a >= 224
                || (a == 100 && (64..=127).contains(&b))
                || (a == 198 && matches!(b, 18 | 19))
                || (a == 192 && b == 0 && c == 0))
        }
        IpAddr::V6(ip) => {
            // Global unicast only, excluding special-use, documentation and 6to4.
            let [a, b, ..] = ip.segments();
            (0x2000..=0x3fff).contains(&a)
                && !(a == 0x2001 && (b < 0x200 || b == 0xdb8))
                && a != 0x2002
                && !(a == 0x3fff && b < 0x1000)
        }
    }
}

async fn media_request(uri: &str) -> Result<(Client, Url)> {
    let url = Url::parse(uri)?;
    ensure!(url.scheme() == "https", "Media requires HTTPS");
    let host = url.host_str().context("Missing media host")?;
    let port = url.port_or_known_default().context("Missing media port")?;
    let host = host.trim_start_matches('[').trim_end_matches(']');
    let addresses: Vec<_> = lookup_host((host, port)).await?.collect();
    ensure!(
        !addresses.is_empty() && addresses.iter().all(|addr| public_ip(addr.ip())),
        "Media host must resolve exclusively to public addresses"
    );
    // Pin DNS for this request, retaining the original hostname for TLS.
    let client = Client::builder()
        .no_proxy()
        .no_gzip()
        .no_brotli()
        .no_deflate()
        .redirect(redirect::Policy::none())
        .resolve_to_addrs(host, &addresses)
        .build()?;
    Ok((client, url))
}

fn remaining_bytes(limit: u64, size: u64) -> Result<u64> {
    limit
        .checked_sub(size)
        .context("Media exceeds maximum size")
}

pub(super) async fn download(
    uri: &str,
    storage: &StorageConfig,
    timeout: Duration,
) -> Result<TempPath> {
    let (client, url) = media_request(uri).await?;
    // Retry connection failures, never repeat a rejected or oversized body.
    let response = super::retry_async(
        || async { Ok(client.get(url.clone()).timeout(timeout).send().await?) },
        super::MAX_RETRIES,
        "fetch_media",
    )
    .await?;
    save_response(response, storage).await
}

async fn save_response(
    mut response: reqwest::Response,
    storage: &StorageConfig,
) -> Result<TempPath> {
    let mut remaining = storage
        .max_file_size_mb
        .checked_mul(1024 * 1024)
        .context("Invalid maximum file size")?;
    ensure!(
        response.status().is_success(),
        "Media HTTP {}",
        response.status()
    );
    if let Some(length) = response.content_length() {
        remaining_bytes(remaining, length)?;
    }

    tokio::fs::create_dir_all(&storage.temp_dir).await?;
    let (file, path) = tempfile::Builder::new()
        .suffix(".media")
        .tempfile_in(&storage.temp_dir)?
        .into_parts();
    let mut file = tokio::fs::File::from_std(file);
    while let Some(chunk) = response.chunk().await? {
        remaining = remaining_bytes(remaining, chunk.len() as u64)?;
        file.write_all(&chunk).await?;
    }
    file.flush().await?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn only_public_https_is_allowed() {
        for uri in [
            "http://8.8.8.8",
            "file:///etc/passwd",
            "ipfs://example",
            "https://127.1",
            "https://0.0.0.0",
            "https://10.1.2.3",
            "https://172.16.0.1",
            "https://192.168.1.1",
            "https://100.64.0.1",
            "https://169.254.169.254",
            "https://[::1]",
            "https://[::ffff:127.0.0.1]",
            "https://[fc00::1]",
            "https://[fe80::1]",
        ] {
            assert!(media_request(uri).await.is_err(), "{uri}");
        }
        // Construct only, never send.
        assert!(media_request("https://8.8.8.8").await.is_ok());
        assert!(media_request("https://[2606:4700:4700::1111]")
            .await
            .is_ok());
    }

    #[tokio::test]
    async fn enforces_declared_and_streamed_limits() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("media");
        let storage = StorageConfig {
            temp_dir: path.to_str().unwrap().into(),
            max_file_size_mb: 1,
            ..crate::config::Config::default().storage
        };
        let limit = 1024 * 1024;
        let oversized = hyper::Response::new(vec![0; limit + 1]);
        assert!(save_response(oversized.into(), &storage).await.is_err());
        assert!(!path.exists(), "known oversized body created a file");

        // No known length. Keep the channel open to ensure we abort before EOF.
        let (mut sender, body) = hyper::Body::channel();
        let response = hyper::Response::new(body).into();
        let send = async {
            sender.send_data(vec![0; limit].into()).await.unwrap();
            sender.send_data(vec![1].into()).await.unwrap();
        };
        let receive =
            tokio::time::timeout(Duration::from_secs(5), save_response(response, &storage));
        let (_, result) = tokio::join!(send, receive);
        assert!(result?.is_err());
        assert_eq!(path.read_dir()?.count(), 0);

        let exact = hyper::Response::new(vec![0; limit]);
        let file = save_response(exact.into(), &storage).await?;
        assert_eq!(file.metadata()?.len(), limit as u64);
        Ok(())
    }
}
