//! Best-effort removal of secrets from text an agent will see.
//!
//! Recognizes private key blocks, tokens with a known shape (cloud, VCS,
//! chat and payment providers, JWTs), credentials embedded in URLs, HTTP
//! authorization headers and `name = value` assignments whose name says it
//! holds a secret. Arbitrary secrets cannot be recognized reliably.
use regex::Regex;
use std::sync::LazyLock;

static PRIVATE_KEY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?s)-----BEGIN [A-Z0-9 ]*PRIVATE KEY(?: BLOCK)?-----.*?(?:-----END [A-Z0-9 ]*PRIVATE KEY(?: BLOCK)?-----|$)",
    )
    .expect("private key pattern")
});
static TOKEN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"\b(?:",
        // OpenAI, Anthropic and compatible API keys.
        r"sk-(?:ant-|proj-)?[A-Za-z0-9_-]{8,}",
        // GitHub, GitLab, npm, Hugging Face, PyPI.
        r"|gh[pousr]_[A-Za-z0-9]{8,}|github_pat_[A-Za-z0-9_]{8,}|glpat-[A-Za-z0-9_-]{8,}",
        r"|npm_[A-Za-z0-9]{16,}|hf_[A-Za-z0-9]{16,}|pypi-[A-Za-z0-9_-]{16,}",
        // Slack, Stripe, SendGrid, Twilio.
        r"|xox[abprs]-[A-Za-z0-9-]{8,}|(?:sk|rk)_(?:live|test)_[A-Za-z0-9]{8,}",
        r"|SG\.[A-Za-z0-9_-]{16,}\.[A-Za-z0-9_-]{16,}|SK[0-9a-f]{32}",
        // AWS access key ids, Google API keys.
        r"|(?:AKIA|ASIA|AGPA|AIDA|AROA)[A-Z0-9]{16}|AIza[0-9A-Za-z_-]{35}",
        // JSON Web Tokens.
        r"|eyJ[A-Za-z0-9_-]{8,}\.eyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}",
        r")",
    ))
    .expect("token pattern")
});
/// `scheme://user:password@host`: keeps the user, hides the password.
static URL_CREDENTIALS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b([a-z][a-z0-9+.-]*://[^\s:/@]+:)[^\s@/]+@").expect("url pattern")
});
static AUTHORIZATION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(authorization|proxy-authorization)\s*:\s*(?:bearer|basic|token)?\s*[^\s,;]+",
    )
    .expect("authorization pattern")
});
const SECRET_NAMES: &str = concat!(
    "(?:password|passwd|passphrase|secret|api[_-]?key|access[_-]?key|",
    "private[_-]?key|access[_-]?token|auth[_-]?token|refresh[_-]?token|client[_-]?secret|token)"
);
// A necessary substring of every assignment key, with the same Unicode case folding.
static SECRET_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!("(?i){SECRET_NAMES}")).expect("secret names"));
static ASSIGNMENT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r#"(?i)\b([a-z0-9_.-]*{SECRET_NAMES}[a-z0-9_.-]*)(["']?\s*[:=]\s*)(?:"[^"\r\n]*"|'[^'\r\n]*'|(?:bearer\s+)?[^\s,;"']+)"#,
    ))
    .expect("secret pattern")
});

/// Best effort only: arbitrary secrets cannot be recognized reliably.
pub fn redact(text: &str) -> String {
    let value = PRIVATE_KEY.replace_all(text, "[REDACTED PRIVATE KEY]");
    let value = TOKEN.replace_all(&value, "[REDACTED TOKEN]");
    let value = URL_CREDENTIALS.replace_all(&value, "${1}[REDACTED]@");
    let value = AUTHORIZATION.replace_all(&value, "$1: [REDACTED]");
    let mut redacted = String::new();
    let mut copied = 0;
    let mut locations = None;
    while let Some(name) = SECRET_NAME.find_at(&value, copied) {
        // A key cannot start before the line containing the next required
        // name or before the end of the preceding assignment match.
        let start = value[copied..name.start()]
            .rfind('\n')
            .map_or(copied, |line| copied + line + 1);
        let locations = locations.get_or_insert_with(|| ASSIGNMENT.capture_locations());
        let Some(matched) = ASSIGNMENT.captures_read_at(locations, &value, start) else {
            break;
        };
        let (key_start, key_end) = locations.get(1).expect("assignment key");
        let (separator_start, separator_end) = locations.get(2).expect("assignment separator");
        if copied == 0 {
            redacted.reserve(value.len());
        }
        redacted.push_str(&value[copied..matched.start()]);
        redacted.push_str(&value[key_start..key_end]);
        redacted.push_str(&value[separator_start..separator_end]);
        redacted.push_str("[REDACTED]");
        copied = matched.end();
    }
    if copied == 0 {
        value.into_owned()
    } else {
        redacted.push_str(&value[copied..]);
        redacted
    }
}

#[cfg(test)]
mod tests {
    use super::redact;

    #[test]
    fn hides_tokens_of_known_shapes() {
        for secret in [
            "sk-proj-abcdefghijklmnop",
            "sk-ant-api03-abcdefghijkl",
            "ghp_abcdefghijklmnopqrst",
            "glpat-abcdefghijklmnop",
            "xoxb-1234567890-abcdefgh",
            "sk_live_abcdefghijklmnop",
            "AKIAIOSFODNN7EXAMPLE",
            "AIzaSyA-abcdefghijklmnopqrstuvwxyz012345",
            "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U",
            "npm_abcdefghijklmnopqrstuvwxyz",
            "hf_abcdefghijklmnopqrstuvwxyz",
        ] {
            let text = format!("value {secret} end");
            let redacted = redact(&text);
            assert!(!redacted.contains(secret), "{secret}: {redacted}");
            assert!(redacted.starts_with("value ") && redacted.ends_with(" end"));
        }
    }

    #[test]
    fn hides_assignments_headers_and_url_passwords_but_keeps_names() {
        let text = "DB_PASSWORD=hunter2 api_key: 'k-123' client_secret=\"abc\" \
                    Authorization: Bearer abc.def postgres://app:s3cret@db:5432/x \
                    \"github_token\": \"value\"";
        let redacted = redact(text);
        for secret in [
            "hunter2",
            "k-123",
            "\"abc\"",
            "abc.def",
            "s3cret",
            "\"value\"",
        ] {
            assert!(!redacted.contains(secret), "{secret}: {redacted}");
        }
        for kept in [
            "DB_PASSWORD=",
            "api_key:",
            "postgres://app:",
            "@db:5432",
            "github_token",
        ] {
            assert!(redacted.contains(kept), "{kept}: {redacted}");
        }
    }

    #[test]
    fn hides_private_key_blocks_including_unterminated_ones() {
        let text = "before\n-----BEGIN RSA PRIVATE KEY-----\nMIIE\n-----END RSA PRIVATE KEY-----\nafter\n-----BEGIN PGP PRIVATE KEY BLOCK-----\nlQ";
        let redacted = redact(text);
        assert!(!redacted.contains("MIIE") && !redacted.contains("lQ"));
        assert!(redacted.contains("before") && redacted.contains("after"));
    }

    #[test]
    fn leaves_ordinary_output_alone() {
        let text = "total 12\ndrwxr-xr-x 2 root root 4096 token_count.rs\nssh user@host -p 22";
        assert_eq!(redact(text), text);
    }

    #[test]
    fn masks_case_folded_assignment_names_after_long_unicode_output() {
        let prefix = "Процесс ▸ fixture completed: no change\n".repeat(800);
        let text = format!("{prefix}DATA_PAſſWORD=example API_KEY: \"dummy\"");
        assert_eq!(
            redact(&text),
            format!("{prefix}DATA_PAſſWORD=[REDACTED] API_KEY: [REDACTED]")
        );
    }

    #[test]
    fn preserves_complete_lines_before_the_first_assignment() {
        let prefix = "ordinary output: ready\r\nПроцесс ▸ completed\n".repeat(20);
        let text = format!("{prefix}CLIENT_SECRET=fixture-only\napi_key: 'value'\nfinished");
        assert_eq!(
            redact(&text),
            format!("{prefix}CLIENT_SECRET=[REDACTED]\napi_key: [REDACTED]\nfinished")
        );
    }

    #[test]
    fn keeps_name_mentions_without_assignments_and_masks_later_fields() {
        let text = "ordinary output\npassword info\nstatus completed\nsecret=fixture-only";
        assert_eq!(
            redact(text),
            "ordinary output\npassword info\nstatus completed\nsecret=[REDACTED]"
        );
        assert_eq!(
            redact("ordinary output\npassword info"),
            "ordinary output\npassword info"
        );
    }

    #[test]
    fn masks_separated_assignments_and_preserves_long_plain_output() {
        let middle = "Процесс ▸ fixture completed: no change\n".repeat(100);
        let text = format!("CLIENT_SECRET=fixture-only\n{middle}api_key: 'value'\n{middle}");
        assert_eq!(
            redact(&text),
            format!("CLIENT_SECRET=[REDACTED]\n{middle}api_key: [REDACTED]\n{middle}")
        );
    }

    #[test]
    #[ignore = "manual large tool and terminal output fixture"]
    fn measure_redacting_long_unicode_output() {
        use std::{hint::black_box, io::Write as _, time::Instant};

        let plain = "Процесс ▸ fixture completed: no change\n".repeat(800);
        let with_secret = format!("{plain}CLIENT_SECRET=fixture-only");
        let masked = format!("{plain}CLIENT_SECRET=[REDACTED]");
        let early = format!("CLIENT_SECRET=fixture-only\n{plain}");
        let early_masked = format!("CLIENT_SECRET=[REDACTED]\n{plain}");
        let dense = "Status fixture CLIENT_SECRET=fixture-only\n".repeat(800);
        let dense_masked = "Status fixture CLIENT_SECRET=[REDACTED]\n".repeat(800);
        for (input, expected) in [
            (&plain, &plain),
            (&with_secret, &masked),
            (&early, &early_masked),
            (&dense, &dense_masked),
        ] {
            assert_eq!(&redact(input), expected);
            let start = Instant::now();
            for _ in 0..120 {
                black_box(redact(black_box(input)));
            }
            writeln!(
                std::io::stdout().lock(),
                "120 redactions of {} bytes in {:?}",
                input.len(),
                start.elapsed()
            )
            .unwrap();
        }
    }
}
