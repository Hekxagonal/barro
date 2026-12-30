//! Parser of the Barro language, written with chumsky.
//!
//! ```text
//! script     = { definition | removal | target }
//! definition = name "=" expr
//! removal    = "remove" "(" name { "," name } ")"
//! target     = "target" name
//! expr       = sum { "|>" call }
//! sum        = product { ("+" | "-") product }
//! product    = unary { ("*" | "/") unary }
//! unary      = [ "-" ] postfix
//! postfix    = atom { "." name [ "(" items ")" ] }
//! atom       = number | text | call | name | "(" items ")" | "[" items "]"
//! text       = '"' anything but '"' and the end of the line '"'
//! call       = name "(" [ arg { "," arg } [ "," ] ] ")"
//! arg        = name ":" expr | name "[" items "]" | expr
//! items      = [ expr { "," expr } [ "," ] ]
//! comment    = "#" until the end of the line
//! ```

use std::sync::Arc;

use chumsky::prelude::*;

use crate::ast::{Arg, BinOp, Definition, Expr, Removal, Span, Spanned, Statement, TargetLine};
use crate::diag::Diagnostic;

type Extra<'a> = extra::Err<Rich<'a, char>>;

/// Result of parsing a script: every statement that could be read, and every
/// syntax error found on the way.
pub struct Parsed {
    pub statements: Vec<Statement>,
    pub errors: Vec<Diagnostic>,
}

impl Parsed {
    /// The definitions of the script, in order.
    pub fn definitions(&self) -> Vec<Definition> {
        self.statements
            .iter()
            .filter_map(|s| match s {
                Statement::Define(d) => Some(d.clone()),
                Statement::Remove(_) | Statement::Target(_) => None,
            })
            .collect()
    }
}

pub fn parse(source: &str) -> Parsed {
    let source = Arc::new(source.to_string());
    let (output, errors) = script().parse(source.as_str()).into_output_errors();
    let statements = output
        .unwrap_or_default()
        .into_iter()
        .flatten()
        .map(|raw| match raw {
            Raw::Define(name, value) => {
                let span = name.span.start..value.span.end.max(name.span.end);
                Statement::Define(Definition {
                    name,
                    value,
                    span,
                    source: source.clone(),
                })
            }
            Raw::Remove(names) => Statement::Remove(Removal {
                names,
                source: source.clone(),
            }),
            Raw::Target(value) => Statement::Target(TargetLine {
                value,
                source: source.clone(),
            }),
        })
        .collect();
    let errors = errors
        .into_iter()
        .map(|e| syntax_error(&e).at(&source, e.span().start..e.span().end))
        .collect();
    Parsed { statements, errors }
}

enum Raw {
    Define(Spanned<String>, Spanned<Expr>),
    Remove(Vec<Spanned<String>>),
    Target(Spanned<String>),
}

fn span_of(span: SimpleSpan) -> Span {
    span.start..span.end
}

fn binary(lhs: Spanned<Expr>, op: BinOp, rhs: Spanned<Expr>) -> Spanned<Expr> {
    let span = lhs.span.start..rhs.span.end;
    Spanned {
        node: Expr::Binary {
            op,
            lhs: Box::new(lhs),
            rhs: Box::new(rhs),
        },
        span,
    }
}

fn script<'a>() -> impl Parser<'a, &'a str, Vec<Option<Raw>>, Extra<'a>> {
    let comment = just('#').then(none_of('\n').repeated()).ignored();
    let pad = text::whitespace()
        .then(comment.then(text::whitespace()).repeated())
        .ignored()
        .boxed();
    let token = |c: &'static str| just(c).padded_by(pad.clone()).ignored().boxed();

    let bare_ident = text::ascii::ident().map_with(|s: &str, e| Spanned {
        node: s.to_string(),
        span: span_of(e.span()),
    });
    let ident = bare_ident.padded_by(pad.clone()).labelled("a name").boxed();

    let number = text::int(10)
        .then(just('.').then(text::digits(10)).or_not())
        .to_slice()
        .map(|s: &str| Expr::Number(s.parse().unwrap_or(f64::NAN)))
        .labelled("a number")
        .boxed();

    // The name of a file: taken as it is written, backslashes and all.
    let text = none_of("\"\n")
        .repeated()
        .to_slice()
        .delimited_by(just('"'), just('"'))
        .map(|s: &str| Expr::Text(s.to_string()))
        .labelled("a text")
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

        // One expression between parentheses is just grouping.
        let tuple = items
            .clone()
            .delimited_by(token("("), token(")"))
            .map(|mut v| match v.len() {
                1 => v.remove(0).node,
                _ => Expr::Tuple(v),
            });

        let atom = choice((
            number,
            text,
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

        let member = token(".")
            .ignore_then(
                bare_ident.then(items.clone().delimited_by(token("("), token(")")).or_not()),
            )
            .map_with(|(name, args), e| (name, args, span_of(e.span()).end))
            .boxed();

        let postfix = atom
            .foldl(member.repeated(), |base, (name, args, end)| {
                let span = base.span.start..end;
                Spanned {
                    node: Expr::Anchor {
                        base: Box::new(base),
                        name,
                        args,
                    },
                    span,
                }
            })
            .boxed();

        let unary = just('-')
            .map_with(|_, e| span_of(e.span()).start)
            .padded_by(pad.clone())
            .or_not()
            .then(postfix)
            .map(
                |(minus, value): (Option<usize>, Spanned<Expr>)| match minus {
                    Some(start) => Spanned {
                        span: start..value.span.end,
                        node: Expr::Neg(Box::new(value)),
                    },
                    None => value,
                },
            )
            .boxed();

        let product = unary
            .clone()
            .foldl(
                choice((token("*").to(BinOp::Mul), token("/").to(BinOp::Div)))
                    .then(unary)
                    .repeated(),
                |lhs, (op, rhs)| binary(lhs, op, rhs),
            )
            .boxed();

        let sum = product
            .clone()
            .foldl(
                choice((token("+").to(BinOp::Add), token("-").to(BinOp::Sub)))
                    .then(product)
                    .repeated(),
                |lhs, (op, rhs)| binary(lhs, op, rhs),
            )
            .boxed();

        sum.foldl(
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
        .clone()
        .then_ignore(token("="))
        .then(expr)
        .map(|(name, value)| Some(Raw::Define(name, value)));

    let removal = ident
        .clone()
        .filter(|name: &Spanned<String>| name.node == "remove")
        .ignore_then(
            ident
                .clone()
                .separated_by(token(","))
                .allow_trailing()
                .at_least(1)
                .collect::<Vec<_>>()
                .delimited_by(token("("), token(")")),
        )
        .map(|names| Some(Raw::Remove(names)));

    // `target = ...` is still a part of that name: a definition is tried first.
    let target = ident
        .clone()
        .filter(|name: &Spanned<String>| name.node == "target")
        .ignore_then(ident.clone())
        .map(|value| Some(Raw::Target(value)));

    // On a syntax error, report it, drop the rest of the line and go on, so
    // one eval returns every error at once.
    let skip_line = none_of('\n')
        .repeated()
        .at_least(1)
        .then(text::whitespace())
        .map(|_| None);

    choice((definition, removal, target))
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
