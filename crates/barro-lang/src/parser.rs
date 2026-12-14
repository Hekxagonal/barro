//! Parser of the Barro language, written with chumsky.
//!
//! ```text
//! script     = { definition }
//! definition = name "=" expr
//! expr       = term { "|>" call }
//! term       = number | call | name | "(" items ")" | "[" items "]"
//! call       = name "(" [ arg { "," arg } [ "," ] ] ")"
//! arg        = name ":" expr | name "[" items "]" | expr
//! items      = [ expr { "," expr } [ "," ] ]
//! comment    = "#" until the end of the line
//! ```

use std::sync::Arc;

use chumsky::prelude::*;

use crate::ast::{Arg, Definition, Expr, Span, Spanned};
use crate::diag::Diagnostic;

type Extra<'a> = extra::Err<Rich<'a, char>>;

/// Result of parsing a script: every definition that could be read, and every
/// syntax error found on the way.
pub struct Parsed {
    pub definitions: Vec<Definition>,
    pub errors: Vec<Diagnostic>,
}

pub fn parse(source: &str) -> Parsed {
    let source = Arc::new(source.to_string());
    let (output, errors) = script().parse(source.as_str()).into_output_errors();
    let definitions = output
        .unwrap_or_default()
        .into_iter()
        .flatten()
        .map(|(name, value, span)| Definition {
            name,
            value,
            span,
            source: source.clone(),
        })
        .collect();
    let errors = errors
        .into_iter()
        .map(|e| syntax_error(&e).at(&source, e.span().start..e.span().end))
        .collect();
    Parsed {
        definitions,
        errors,
    }
}

type RawDefinition = (Spanned<String>, Spanned<Expr>, Span);

fn span_of(span: SimpleSpan) -> Span {
    span.start..span.end
}

fn script<'a>() -> impl Parser<'a, &'a str, Vec<Option<RawDefinition>>, Extra<'a>> {
    let comment = just('#').then(none_of('\n').repeated()).ignored();
    let pad = text::whitespace()
        .then(comment.then(text::whitespace()).repeated())
        .ignored()
        .boxed();
    let token = |c: &'static str| just(c).padded_by(pad.clone()).ignored().boxed();

    let ident = text::ascii::ident()
        .map_with(|s: &str, e| Spanned {
            node: s.to_string(),
            span: span_of(e.span()),
        })
        .padded_by(pad.clone())
        .labelled("a name")
        .boxed();

    let number = just('-')
        .or_not()
        .then(text::int(10))
        .then(just('.').then(text::digits(10)).or_not())
        .to_slice()
        .map(|s: &str| Expr::Number(s.parse().unwrap_or(f64::NAN)))
        .labelled("a number")
        .boxed();

    let expr = recursive(|expr| {
        let items = expr
            .clone()
            .separated_by(token(","))
            .allow_trailing()
            .collect::<Vec<Spanned<Expr>>>()
            .boxed();

        let list = items
            .clone()
            .delimited_by(token("["), token("]"))
            .map_with(|v, e| Spanned {
                node: Expr::List(v),
                span: span_of(e.span()),
            })
            .boxed();

        let arg = choice((
            ident
                .clone()
                .then_ignore(token(":"))
                .then(expr.clone())
                .map(|(name, value)| Arg {
                    name: Some(name),
                    value,
                }),
            ident.clone().then(list.clone()).map(|(name, value)| Arg {
                name: Some(name),
                value,
            }),
            expr.clone().map(|value| Arg { name: None, value }),
        ))
        .labelled("an argument");

        let call = ident
            .clone()
            .then(
                arg.separated_by(token(","))
                    .allow_trailing()
                    .collect::<Vec<Arg>>()
                    .delimited_by(token("("), token(")")),
            )
            .map_with(|(name, args), e| (name, args, span_of(e.span())))
            .boxed();

        let tuple = items
            .clone()
            .delimited_by(token("("), token(")"))
            .map(Expr::Tuple);

        let term = choice((
            number,
            call.clone()
                .map(|(name, args, _)| Expr::Call { name, args }),
            text::ascii::ident().map(|s: &str| Expr::Ref(s.to_string())),
            tuple,
            list.clone().map(|l| l.node),
        ))
        .map_with(|node, e| Spanned {
            node,
            span: span_of(e.span()),
        })
        .padded_by(pad.clone())
        .labelled("an expression")
        .boxed();

        term.foldl(
            token("|>").ignore_then(call).repeated(),
            |lhs, (name, mut args, call_span)| {
                let span = lhs.span.start..call_span.end;
                args.insert(
                    0,
                    Arg {
                        name: None,
                        value: lhs,
                    },
                );
                Spanned {
                    node: Expr::Call { name, args },
                    span,
                }
            },
        )
    });

    let definition = ident
        .then_ignore(token("="))
        .then(expr)
        .map_with(|(name, value), e| {
            let span = name.span.start..value.span.end.max(name.span.end);
            let _ = e;
            Some((name, value, span))
        });

    // On a syntax error, report it, drop the rest of the line and go on, so
    // one eval returns every error at once.
    let skip_line = none_of('\n')
        .repeated()
        .at_least(1)
        .then(text::whitespace())
        .map(|_| None);

    definition
        .recover_with(via_parser(skip_line))
        .repeated()
        .collect::<Vec<_>>()
        .padded_by(pad)
        .then_ignore(end())
}

fn syntax_error(error: &Rich<'_, char>) -> Diagnostic {
    let found = match error.found() {
        Some(c) => format!("unexpected `{c}`"),
        None => "the script ended too early".to_string(),
    };
    let mut expected: Vec<String> = error
        .expected()
        .map(|p| match p.to_string().as_str() {
            "end of input" => "the end of the script".to_string(),
            "something else" => "something else".to_string(),
            "any" => "any character".to_string(),
            other => other.replace('\'', "`"),
        })
        .collect();
    expected.sort();
    expected.dedup();
    let diagnostic = Diagnostic::error(format!("syntax error: {found}"));
    match expected.len() {
        0 => diagnostic,
        1 => diagnostic.help(format!("expected {} here", expected[0])),
        n => diagnostic.help(format!(
            "expected {} or {} here",
            expected[..n - 1].join(", "),
            expected[n - 1]
        )),
    }
}
