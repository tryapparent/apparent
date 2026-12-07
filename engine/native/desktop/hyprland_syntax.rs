use anyhow::{Result, bail};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Syntax {
    Lua,
    Hyprlang,
}

pub(super) fn detect(request: impl FnOnce(&str) -> Result<String>) -> Result<Syntax> {
    match request("eval return")?.trim() {
        "ok" => Ok(Syntax::Lua),
        "unknown request" | "eval is only supported with the lua config manager" => {
            Ok(Syntax::Hyprlang)
        }
        other => bail!("Unexpected Hyprland eval response: {other}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chooses_lua_when_eval_succeeds() {
        let syntax = detect(|command| {
            assert_eq!(command, "eval return");
            Ok("ok\n".into())
        });
        assert_eq!(syntax.unwrap(), Syntax::Lua);
    }

    #[test]
    fn recognizes_older_and_hyprlang_compositors() {
        for reply in [
            "unknown request",
            "eval is only supported with the lua config manager",
        ] {
            assert_eq!(detect(|_| Ok(reply.into())).unwrap(), Syntax::Hyprlang);
        }
    }

    #[test]
    fn rejects_unexpected_responses_and_transport_failures() {
        assert!(detect(|_| Ok(String::new())).is_err());
        assert!(detect(|_| Ok("error: 3 unexpected Lua error".into())).is_err());
        assert!(detect(|_| bail!("socket timed out")).is_err());
    }
}
