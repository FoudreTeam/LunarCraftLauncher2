//! Annonces du flux RSS de LunarCraft.

use quick_xml::events::Event;
use quick_xml::Reader;
use serde::Serialize;

use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NewsItem {
    pub title: String,
    pub link: String,
    pub author: String,
    /// Date au format ISO 8601 (vide si inconnue).
    pub date: String,
    /// Contenu HTML (nettoyé côté interface avant affichage).
    pub content: String,
    pub comments: String,
}

pub fn parse(xml: &str) -> Vec<NewsItem> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);
    let mut items = Vec::new();
    let mut current: Option<NewsItem> = None;
    let mut field: Option<String> = None;
    let mut text = String::new();
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                if name == "item" || name == "entry" {
                    current = Some(NewsItem::default());
                } else if current.is_some() {
                    field = Some(name);
                    text.clear();
                }
            }
            Ok(Event::Empty(e)) => {
                // Atom : <link href="…"/>
                if let Some(item) = current.as_mut() {
                    if e.name().as_ref() == b"link" {
                        for a in e.attributes().flatten() {
                            if a.key.as_ref() == b"href" && item.link.is_empty() {
                                item.link = String::from_utf8_lossy(&a.value).to_string();
                            }
                        }
                    }
                }
            }
            Ok(Event::Text(t)) => {
                if field.is_some() {
                    text.push_str(&t.unescape().map(|c| c.to_string()).unwrap_or_default());
                }
            }
            Ok(Event::CData(c)) => {
                if field.is_some() {
                    text.push_str(&String::from_utf8_lossy(&c.into_inner()));
                }
            }
            Ok(Event::End(e)) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                if name == "item" || name == "entry" {
                    if let Some(item) = current.take() {
                        items.push(item);
                    }
                } else if let (Some(item), Some(f)) = (current.as_mut(), field.as_ref()) {
                    if *f == name {
                        let value = std::mem::take(&mut text);
                        match name.as_str() {
                            "title" => item.title = value,
                            "link" if item.link.is_empty() => item.link = value,
                            "author" | "dc:creator" if item.author.is_empty() => item.author = value,
                            "pubDate" | "published" | "updated" if item.date.is_empty() => item.date = to_iso(&value),
                            "content:encoded" | "content" => item.content = value,
                            "description" | "summary" if item.content.is_empty() => item.content = value,
                            "comments" => item.comments = value,
                            _ => {}
                        }
                        field = None;
                    }
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    items
}

fn to_iso(s: &str) -> String {
    chrono::DateTime::parse_from_rfc2822(s.trim())
        .or_else(|_| chrono::DateTime::parse_from_rfc3339(s.trim()))
        .map(|d| d.to_rfc3339())
        .unwrap_or_default()
}

pub async fn fetch(client: &reqwest::Client, url: &str) -> AppResult<Vec<NewsItem>> {
    let res = client
        .get(url)
        .header("Cache-Control", "no-cache")
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .await
        .map_err(|e| AppError::network(tr!("Impossible de charger les annonces", "Couldn't load the news"), e))?;
    let text = res.text().await.map_err(|e| AppError::network(tr!("Impossible de charger les annonces", "Couldn't load the news"), e))?;
    let mut items = parse(&text);
    items.sort_by(|a, b| b.date.cmp(&a.date));
    Ok(items)
}

#[cfg(test)]
mod tests {
    #[test]
    fn parses_rss() {
        let xml = r#"<?xml version="1.0"?><rss xmlns:content="http://purl.org/rss/1.0/modules/content/" xmlns:dc="http://purl.org/dc/elements/1.1/"><channel><title>x</title>
        <item><title>Réouverture &amp; fête</title><link>https://a/1</link><dc:creator>Foudre</dc:creator><pubDate>Sat, 28 Nov 2026 10:00:00 +0100</pubDate>
        <content:encoded><![CDATA[<p>Bonjour <b>à tous</b></p>]]></content:encoded><comments>https://a/1#c</comments></item>
        <item><title>Deux</title><description>Texte</description></item></channel></rss>"#;
        let items = super::parse(xml);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].title, "Réouverture & fête");
        assert_eq!(items[0].author, "Foudre");
        assert!(items[0].content.contains("<b>à tous</b>"));
        assert!(items[0].date.starts_with("2026-11-28T10:00:00"));
        assert_eq!(items[1].content, "Texte");
    }
}
