//! Renders a campaign's body for one subscriber.

use minijinja::{AutoEscape, Environment, context};
use pulldown_cmark::{Options, Parser, html};

use crate::models::Format;

/// How much work one render may do, roughly in template steps: plenty for a newsletter, and a
/// stop for a loop that never ends.
const FUEL: u64 = 200_000;

/// What a campaign's template sees about the person it goes to.
pub(crate) struct Recipient<'a> {
    pub name: Option<&'a str>,
    pub email: &'a str,
    pub list: &'a str,
    pub unsubscribe_url: &'a str,
}

impl Recipient<'static> {
    /// The recipient a campaign is rendered for when it is created, to find mistakes early.
    pub(crate) fn sample() -> Self {
        Self {
            name: Some("Ann"),
            email: "ann@example.com",
            list: "Example list",
            unsubscribe_url: "https://example.com/unsubscribe",
        }
    }
}

/// The HTML body, and the plain-text part when the campaign has one.
pub(crate) struct Rendered {
    pub html: String,
    pub text: Option<String>,
}

/// Renders `body` in `format`, and `text` if given, for `recipient`. Values put into an HTML or
/// Markdown body are escaped, so a subscriber named `<script>` stays text.
pub(crate) fn render(
    format: Format,
    body: &str,
    text: Option<&str>,
    recipient: &Recipient<'_>,
) -> laravel::Result<Rendered> {
    let ctx = context! {
        subscriber => context! { name => recipient.name, email => recipient.email },
        list => context! { name => recipient.list },
        unsubscribe_url => recipient.unsubscribe_url,
    };
    let rendered = environment(AutoEscape::Html)
        .render_str(body, &ctx)
        .map_err(|e| template_error("body", &e))?;
    let html = match format {
        Format::Html | Format::Template => rendered,
        Format::Markdown => markdown(&rendered),
    };
    let text = match text {
        Some(text) => Some(
            environment(AutoEscape::None)
                .render_str(text, &ctx)
                .map_err(|e| template_error("text", &e))?,
        ),
        None => None,
    };
    Ok(Rendered { html, text })
}

fn environment(escape: AutoEscape) -> Environment<'static> {
    let mut env = Environment::new();
    env.set_fuel(Some(FUEL));
    env.set_auto_escape_callback(move |_| escape.clone());
    env
}

fn markdown(source: &str) -> String {
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    let mut out = String::new();
    html::push_html(&mut out, Parser::new_ext(source, options));
    out
}

fn template_error(part: &str, error: &minijinja::Error) -> laravel::Error {
    let line = error.line().map_or_else(String::new, |line| format!(" on line {line}"));
    laravel::Error::msg(format!("the campaign's {part} doesn't render{line}: {error}"))
}

#[cfg(test)]
mod tests {
    use super::{Recipient, render};
    use crate::models::Format;

    #[test]
    fn markdown_with_escaped_values() {
        let recipient = Recipient {
            name: Some("<b>Ann</b>"),
            ..Recipient::sample()
        };
        let out = render(
            Format::Markdown,
            "# Hi {{ subscriber.name }}\n\n[Leave]({{ unsubscribe_url }})",
            Some("Hi {{ subscriber.name }}"),
            &recipient,
        )
        .unwrap();
        assert!(out.html.contains("<h1>Hi &lt;b&gt;Ann&lt;/b&gt;</h1>"), "{}", out.html);
        assert!(
            out.html.contains("href=\"https://example.com/unsubscribe\""),
            "{}",
            out.html
        );
        assert_eq!(out.text.as_deref(), Some("Hi <b>Ann</b>"));
    }

    #[test]
    fn errors_name_the_line() {
        let error = render(Format::Html, "<p>ok</p>\n{% if %}", None, &Recipient::sample())
            .err()
            .expect("an error")
            .to_string();
        assert!(error.contains("line 2"), "{error}");
    }

    #[test]
    fn endless_loops_stop() {
        let body = "{% for i in range(100000) %}{% for j in range(100000) %}x{% endfor %}{% endfor %}";
        assert!(render(Format::Html, body, None, &Recipient::sample()).is_err());
    }
}
