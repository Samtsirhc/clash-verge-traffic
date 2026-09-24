use super::Classification;

pub fn software_group(app: &str, path: &str) -> String {
    let path = path.replace('\\', "/").to_lowercase();
    if [
        "/openai/codex/",
        "/openai/chatgpt/",
        "/windowsapps/openai.codex_",
        "/windowsapps/openai.chatgpt_",
    ]
    .iter()
    .any(|part| path.contains(part))
    {
        "OpenAI".into()
    } else {
        app.into()
    }
}

fn suffix(host: &str, domain: &str) -> bool {
    host == domain || host.strip_suffix(domain).is_some_and(|s| s.ends_with('.'))
}

pub fn classify(process: &str, path: &str, host: &str) -> Classification {
    let path = path.replace('\\', "/").to_lowercase();
    let exe = if process.is_empty() {
        path.rsplit('/').next().unwrap_or("")
    } else {
        process
    };
    let exe = exe.to_lowercase();
    let h = host.trim_end_matches('.').to_lowercase();
    let (service, purpose) = if [
        "steamcontent.com",
        "steamserver.net",
        "steamcdn-a.akamaihd.net",
        "steampipe.akamaized.net",
        "dl.steam.clngaa.com",
    ]
    .iter()
    .any(|d| suffix(&h, d))
    {
        ("Steam", "downloads")
    } else if ["steampowered.com", "steamcommunity.com", "steamstatic.com"]
        .iter()
        .any(|d| suffix(&h, d))
    {
        ("Steam", "community")
    } else if ["openai.com", "chatgpt.com", "oaistatic.com", "oaiusercontent.com"]
        .iter()
        .any(|d| suffix(&h, d))
    {
        ("OpenAI", "requests")
    } else {
        ("unknown", "other")
    };
    let known = [
        ("Steam", &["steam.exe", "steamwebhelper.exe"][..], "/steam/"),
        ("Edge", &["msedge.exe"][..], "/microsoft/edge/"),
        ("Chrome", &["chrome.exe"][..], "/google/chrome/"),
        ("Firefox", &["firefox.exe"][..], "/mozilla firefox/"),
        ("Codex", &["codex.exe"][..], "codex"),
        ("ChatGPT", &["chatgpt.exe"][..], "chatgpt"),
        (
            "WeChat",
            &["weixin.exe", "wechat.exe", "wechatappex.exe"][..],
            "/tencent/",
        ),
        (
            "WPS",
            &["wps.exe", "et.exe", "wpp.exe", "wpscloudsvr.exe"][..],
            "/kingsoft/",
        ),
        (
            "Epic Games Launcher",
            &["epicgameslauncher.exe", "epicwebhelper.exe"][..],
            "/epic games/",
        ),
    ];
    let mut app = if exe.is_empty() {
        "unknown".to_owned()
    } else {
        exe.clone()
    };
    let mut evidence = if path.is_empty() {
        "process-only"
    } else {
        "process-path"
    };
    for (name, processes, directory) in known {
        if processes.contains(&exe.as_str()) && path.contains(directory) {
            app = name.into();
            evidence = "builtin-path-v1";
            break;
        }
    }
    if [
        "com.docker.backend.exe",
        "wslservice.exe",
        "msedgewebview2.exe",
        "svchost.exe",
    ]
    .contains(&exe.as_str())
    {
        evidence = "shared-host";
    }
    Classification {
        app,
        service: service.into(),
        purpose: purpose.into(),
        evidence: evidence.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn openai_software_family_uses_installation_not_destination() {
        assert_eq!(
            software_group(
                "ChatGPT",
                "C:/Program Files/WindowsApps/OpenAI.Codex_1.0/app/ChatGPT.exe"
            ),
            "OpenAI"
        );
        assert_eq!(
            software_group("Codex", "C:/Users/Test/AppData/Local/OpenAI/Codex/bin/codex.exe"),
            "OpenAI"
        );
        assert_eq!(
            software_group(
                "node_repl.exe",
                "C:/Users/Test/AppData/Local/OpenAI/Codex/runtimes/cua_node/bin/node_repl.exe"
            ),
            "OpenAI"
        );
        let browser = classify(
            "msedge.exe",
            "C:/Program Files/Microsoft/Edge/Application/msedge.exe",
            "chatgpt.com",
        );
        assert_eq!(
            software_group(&browser.app, "C:/Program Files/Microsoft/Edge/Application/msedge.exe"),
            "Edge"
        );
        assert_eq!(software_group("ChatGPT.exe", "C:/Other/ChatGPT.exe"), "ChatGPT.exe");
    }
    #[test]
    fn browser_service_and_owner_stay_separate() {
        let c = classify(
            "msedge.exe",
            "C:/Program Files/Microsoft/Edge/Application/msedge.exe",
            "steamcommunity.com",
        );
        assert_eq!(c.app, "Edge");
        assert_eq!(c.service, "Steam");
        assert_eq!(
            classify("game.exe", "C:/Steam/steamapps/game.exe", "steamcommunity.com").app,
            "game.exe"
        );
        assert_eq!(classify("", "", "steamcommunity.com.evil.example").service, "unknown");
        assert_eq!(
            classify("steamwebhelper.exe", "C:/Other/steamwebhelper.exe", "").app,
            "steamwebhelper.exe"
        );
    }
}
