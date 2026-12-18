//! Optional local template checks in the native visual runner.
use super::*;

pub(super) struct LayoutContract {
    profile: Value,
    home: BTreeMap<u32, u64>,
}

impl LayoutContract {
    pub(super) fn load(queue: &mut VecDeque<String>, limit: usize) -> Result<Option<Self>, String> {
        let Some(path) = std::env::var_os("BEETLE_LAYOUT_PROFILE") else {
            return Ok(None);
        };
        let profile: Value = serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        let routes = profile["routes"].as_array().ok_or("Profile needs routes")?;
        if routes.first().and_then(Value::as_str) != Some("/") || routes.len() > limit {
            return Err(
                "Put / first and set --max-routes at least as high as the profile route count"
                    .into(),
            );
        }
        for item in routes.iter().rev() {
            let route = item.as_str().ok_or("Invalid profile route")?;
            let idx = queue
                .iter()
                .position(|r| r == route)
                .ok_or_else(|| format!("No local page for {route}"))?;
            queue.remove(idx);
            queue.push_front(route.to_owned());
        }
        Ok(Some(Self {
            profile,
            home: BTreeMap::new(),
        }))
    }

    pub(super) fn audit(
        &mut self,
        cdp: &mut CdpClient,
        route: &str,
        findings: &mut Vec<Finding>,
    ) -> Result<(), String> {
        if !self.profile["routes"]
            .as_array()
            .is_some_and(|a| a.iter().any(|r| r == route))
        {
            return Ok(());
        }
        for width in [320u32, 390, 768, 1440] {
            cdp.send(
                "Emulation.setDeviceMetricsOverride",
                json!({"width":width,"height":860,"deviceScaleFactor":1,"mobile":false}),
            )?;
            thread::sleep(Duration::from_millis(80));
            let reference = self.home.get(&width).copied().unwrap_or_default();
            let state = cdp.eval_json(
                &format!(
                    "({})({},{reference})",
                    include_str!("layout.js"),
                    self.profile
                ),
                true,
            )?;
            let height = state["height"]
                .as_u64()
                .ok_or("Missing header measurement")?;
            if route == "/" {
                self.home.insert(width, height);
            }
            let mut issues = state["issues"]
                .as_array()
                .ok_or("Missing layout results")?
                .clone();
            if state["hasContrast"] == true {
                for dark in [false, true] {
                    let samples = cdp.eval_json(
                        &format!(
                            "({})({},{},{dark})",
                            include_str!("ink.js"),
                            self.profile["contrast"],
                            self.profile["toggle"]
                        ),
                        true,
                    )?;
                    if samples.as_array().is_some_and(|a| !a.is_empty()) {
                        let screenshot =
                            cdp.send("Page.captureScreenshot", json!({"format":"png"}))?;
                        let pixels = cdp.eval_json(
                            &format!(
                                "({})({},{})",
                                include_str!("contrast.js"),
                                samples,
                                screenshot["data"]
                            ),
                            true,
                        )?;
                        for mut item in pixels
                            .as_array()
                            .ok_or("Missing pixel results")?
                            .iter()
                            .cloned()
                        {
                            item["alternateTheme"] = json!(dark);
                            issues.push(item);
                        }
                    }
                    if dark {
                        cdp.eval_json(&format!("(()=>{{const b=document.querySelector({});if(b?.tagName==='BUTTON'&&!b.form)b.click();return 'true'}})()",self.profile["toggle"]),false)?;
                    }
                }
            }
            for issue in issues {
                let id = issue["rule"].as_str().ok_or("Missing rule")?;
                let sel = issue["selector"].as_str().unwrap_or_default();
                let detail = issue["detail"].as_str().unwrap_or_default();
                findings.push(visual_finding(
                    id,
                    Severity::P1,
                    &format!("{route}::{id}::{width}::{sel}::{}", issue["alternateTheme"]),
                    format!("{id} at {width}px on {route}"),
                    detail.to_owned(),
                    route,
                    Some(sel.to_owned()),
                    Some(json!({"width":width,"measurement":issue})),
                    "Compare the component with the home template at the reported width and theme.",
                    &template_key_for(route),
                ));
            }
        }
        Ok(())
    }
}
