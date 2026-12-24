//! Tijdelijk: de open Open Calc Studio, tot zij een `calc-cli` heeft (haar issue #236).
//!
//! Haar opdrachten zijn al die van de afspraak, maar haar MCP-server is een
//! Node-programma. Hier staat het beetje MCP dat de launcher vraagt, bovenop de poort
//! waar de open app zelf op luistert.

use serde_json::{json, Value};
use std::time::{Duration, Instant};

pub struct Calc {
    client: reqwest::blocking::Client,
    url: String,
    key: String,
}

/// Zo lang wacht een vraag bij het starten, voor de volgende komt.
const AGAIN: Duration = Duration::from_secs(3);
const GONE: &str = "The app closed the connection.";
const RUN: &str = "calc_command_run";
const SEARCH: &str = "calc_command_search";

impl Calc {
    pub fn new(client: reqwest::blocking::Client, port: u16, key: String) -> Self {
        Self { client, url: format!("http://127.0.0.1:{port}/api/v1/command"), key }
    }

    /// Het antwoord dat een MCP-server hierop zou geven.
    pub fn answer(&self, method: &str, params: &Value, limit: Duration) -> Result<Value, String> {
        let text = |result: Value| json!({ "content": [{ "type": "text", "text": result.to_string() }] });
        match (method, params["name"].as_str()) {
            ("tools/list", _) => Ok(json!({ "tools": [{ "name": RUN }, { "name": SEARCH }] })),
            ("tools/call", Some(SEARCH)) => self.search(&params["arguments"], limit).map(text),
            // Een opdracht die niet lukt, is een antwoord; geen verbinding is dat niet.
            ("tools/call", Some(name)) => Ok(match self.tool(name, &params["arguments"], limit)? {
                Ok(result) => text(result),
                Err(why) => json!({ "content": [{ "type": "text", "text": why }], "isError": true }),
            }),
            _ => self.wait(limit).map(|_| json!({})),
        }
    }

    /// Haar poort is er eerder dan haar scherm, en een vraag die te vroeg komt, raakt daar
    /// kwijt. Daarom vraagt de launcher om de lijst tot er een antwoord is.
    fn wait(&self, limit: Duration) -> Result<Value, String> {
        let until = Instant::now() + limit;
        loop {
            match self.search(&json!({}), AGAIN) {
                Err(why) if why == GONE && Instant::now() < until => std::thread::sleep(Duration::from_millis(300)),
                answer => return answer,
            }
        }
    }

    /// Zoeken heette tot en met 2026.52 `calc_command_list`, en gaf zonder zoekwoord ook
    /// de uitleg.
    fn search(&self, arguments: &Value, limit: Duration) -> Result<Value, String> {
        if let Ok(found) = self.tool(SEARCH, arguments, limit)? {
            return Ok(found);
        }
        let words = &arguments["search"];
        let mut found = self.tool("calc_command_list", &if words.is_string() { json!({ "search": words }) } else { json!({}) }, limit)??;
        if !words.is_string() {
            let names: Vec<Value> = found["commands"].as_array_mut().into_iter().flatten().map(|c| c["id"].take()).collect();
            return Ok(json!({ "names": names }));
        }
        Ok(found)
    }

    /// Wat de app zelf antwoordt; de buitenste fout is die van de verbinding.
    fn tool(&self, name: &str, arguments: &Value, limit: Duration) -> Result<Result<Value, String>, String> {
        let arguments = if arguments.is_object() { arguments.clone() } else { json!({}) };
        let body = json!({ "action": "calc.tool", "params": { "name": name, "args": arguments } });
        let response = self.client.post(&self.url).timeout(limit).bearer_auth(&self.key).json(&body).send().map_err(|_| GONE)?;
        let status = response.status();
        let mut answer: Value = response.json().unwrap_or_default();
        if answer["success"] == true {
            return Ok(Ok(answer["result"].take()));
        }
        match answer["error"].as_str() {
            Some(why) if status.as_u16() != 401 => Ok(Err(why.into())),
            _ => Err(format!("The app refused the connection ({status}).")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    #[test]
    fn asks_again_until_the_app_is_ready() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            // De eerste vraag raakt kwijt.
            drop(listener.accept());
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let _ = stream.read(&mut [0; 4096]);
                let body = r#"{"success":true,"result":{"commands":[{"id":"row.add"}],"names":["row.add"]}}"#;
                write!(stream, "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
            }
        });
        let calc = Calc::new(reqwest::blocking::Client::builder().no_proxy().build().unwrap(), port, "k".into());
        assert_eq!(calc.answer("initialize", &json!({}), Duration::from_secs(10)), Ok(json!({})));
    }
}
