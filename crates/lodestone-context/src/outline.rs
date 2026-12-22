//! What a source file declares, read with tree-sitter: the names and signatures one needs to find
//! one's way, without the code in them.

use std::ops::{ControlFlow, Range};
use std::time::{Duration, Instant};

use tree_sitter::{Language, Node, ParseOptions, ParseState, Parser, Tree};

/// A longer file is generated, or not one to read on a map.
const MAX_BYTES: usize = 300_000;
/// Most characters of one signature.
const MAX_SIGNATURE: usize = 160;
/// Most declarations of one file.
const MAX_DECLARATIONS: usize = 40;
/// How deep declarations are looked for: a method of a class in a module.
const MAX_DEPTH: usize = 3;
/// A nested node deeper than this is no signature that a person wrote.
const MAX_NESTING: usize = 40;
/// Most nodes around a declaration that say nothing themselves, such as `export` and `declare`.
const MAX_WRAPPERS: usize = 4;
/// The parser reports after a fixed amount of work. Code that a person wrote gives 60 bytes and
/// more for each report. Below this, a file has so many meanings that it would take all memory.
const MIN_PROGRESS: usize = 30;
/// Reports before that counts: a file may have a hard beginning.
const FIRST_REPORTS: usize = 100;
/// Longest time for one file, whatever is in it.
const MAX_TIME: Duration = Duration::from_secs(1);

/// One thing a file declares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declaration {
    /// How deep it is inside others: 0 for the file itself, 1 for a method of a class.
    pub depth: usize,
    /// It, up to its body, on one line.
    pub signature: String,
}

/// The languages that are understood.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Syntax {
    Rust,
    TypeScript,
    Tsx,
    JavaScript,
    Python,
    Java,
    Go,
}

impl Syntax {
    fn of(path: &str) -> Option<Self> {
        let (_, ending) = path.rsplit_once('.')?;
        Some(match ending {
            "rs" => Self::Rust,
            "ts" | "mts" | "cts" => Self::TypeScript,
            "tsx" => Self::Tsx,
            "js" | "jsx" | "mjs" | "cjs" => Self::JavaScript,
            "py" | "pyi" => Self::Python,
            "java" => Self::Java,
            "go" => Self::Go,
            _ => return None,
        })
    }

    fn language(self) -> Language {
        match self {
            Self::Rust => tree_sitter_rust::LANGUAGE,
            Self::TypeScript => tree_sitter_typescript::LANGUAGE_TYPESCRIPT,
            Self::Tsx => tree_sitter_typescript::LANGUAGE_TSX,
            Self::JavaScript => tree_sitter_javascript::LANGUAGE,
            Self::Python => tree_sitter_python::LANGUAGE,
            Self::Java => tree_sitter_java::LANGUAGE,
            Self::Go => tree_sitter_go::LANGUAGE,
        }
        .into()
    }
}

/// What a node of the syntax tree is for the outline. The names of the languages do not clash.
enum Role {
    /// It is listed.
    Declared,
    /// It is listed, and so is what is declared in it.
    Holder,
    /// Only what is in it counts, such as `export` around a function.
    Wrapper,
    /// It is not looked at.
    Other,
}

fn role(kind: &str) -> Role {
    match kind {
        // Rust
        "function_item"
        | "function_signature_item"
        | "struct_item"
        | "enum_item"
        | "union_item"
        | "type_item"
        | "const_item"
        | "static_item"
        | "macro_definition"
        // TypeScript and JavaScript
        | "function_declaration"
        | "generator_function_declaration"
        | "function_signature"
        | "type_alias_declaration"
        | "enum_declaration"
        | "lexical_declaration"
        | "method_definition"
        | "abstract_method_signature"
        // Python
        | "function_definition"
        // Java
        | "annotation_type_declaration"
        | "constructor_declaration"
        // Go, and `method_declaration` of Java too
        | "method_declaration"
        | "type_spec"
        | "type_alias" => Role::Declared,
        "impl_item"
        | "trait_item"
        | "mod_item"
        | "class_declaration"
        | "abstract_class_declaration"
        | "class_definition"
        | "interface_declaration"
        | "record_declaration"
        | "internal_module" => Role::Holder,
        "export_statement"
        | "ambient_declaration"
        | "expression_statement"
        | "decorated_definition"
        | "type_declaration" => Role::Wrapper,
        _ => Role::Other,
    }
}

/// What the file at `path` declares. Empty for a language that is not known, and for a file that is
/// too long or has nothing to declare. A mistake in the file only leaves out what it touches.
pub fn outline(path: &str, text: &str) -> Vec<Declaration> {
    let Some(syntax) = Syntax::of(path).filter(|_| text.len() <= MAX_BYTES) else {
        return Vec::new();
    };
    let mut parser = Parser::new();
    if parser.set_language(&syntax.language()).is_err() {
        return Vec::new();
    }
    let Some(tree) = parse(&mut parser, text) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    collect(tree.root_node(), text, 0, &mut found);
    found
}

/// Reads a file, unless that takes more work than its length explains.
fn parse(parser: &mut Parser, text: &str) -> Option<Tree> {
    let began = Instant::now();
    let mut reports = 0;
    let mut watch = |state: &ParseState| {
        reports += 1;
        let expected = FIRST_REPORTS + state.current_byte_offset() / MIN_PROGRESS;
        if reports > expected || began.elapsed() > MAX_TIME {
            return ControlFlow::Break(());
        }
        ControlFlow::Continue(())
    };
    let options = ParseOptions::new().progress_callback(&mut watch);
    let mut rest = |at: usize, _| text.as_bytes().get(at..).unwrap_or_default();
    parser.parse_with_options(&mut rest, None, Some(options))
}

fn collect(inside: Node<'_>, text: &str, depth: usize, found: &mut Vec<Declaration>) {
    for node in inside.named_children(&mut inside.walk()) {
        visit(node, node, text, (depth, 0), found);
    }
}

/// Looks at one node. `outer` is what its signature begins with: the `export` around it. `level` is
/// how many declarations and how many wrappers are around it.
fn visit(
    outer: Node<'_>,
    node: Node<'_>,
    text: &str,
    (depth, wrappers): (usize, usize),
    found: &mut Vec<Declaration>,
) {
    if found.len() >= MAX_DECLARATIONS || wrappers > MAX_WRAPPERS {
        return;
    }
    let role = role(node.kind());
    match role {
        Role::Other => {}
        Role::Wrapper => {
            // Only `export` and `declare` are part of what they stand before.
            let begins = matches!(node.kind(), "export_statement" | "ambient_declaration");
            for child in node.named_children(&mut node.walk()) {
                let outer = if begins { outer } else { child };
                visit(outer, child, text, (depth, wrappers + 1), found);
            }
        }
        Role::Declared | Role::Holder => {
            // A `const` inside a class or a module is no part of what the file offers.
            let inner_value = node.kind() == "lexical_declaration" && depth > 0;
            if inner_value || is_test_module(node, text) {
                return;
            }
            let Some(signature) = signature(outer, node, text) else {
                return;
            };
            found.push(Declaration { depth, signature });
            let body = node.child_by_field_name("body");
            if let (Role::Holder, Some(body)) = (role, body.filter(|_| depth + 1 < MAX_DEPTH)) {
                collect(body, text, depth + 1, found);
            }
        }
    }
}

/// Tests are found by their files, and would fill the map.
fn is_test_module(node: Node<'_>, text: &str) -> bool {
    let name = node.child_by_field_name("name");
    node.kind() == "mod_item" && name.is_some_and(|n| &text[n.byte_range()] == "tests")
}

/// The text from `outer` to the body or the value of `node`, on one line. Values are never shown:
/// one could be a password. `None` when it is not clear what is a value.
fn signature(outer: Node<'_>, node: Node<'_>, text: &str) -> Option<String> {
    let end = end_of_signature(node, text);
    let mut left_out = Vec::new();
    if !leave_out(outer, end, 0, &mut left_out) {
        return None;
    }
    let mut shown = String::new();
    if matches!(node.kind(), "type_spec" | "type_alias") {
        // Go says it once for a whole group.
        shown.push_str("type ");
    }
    let mut at = outer.start_byte();
    for (range, instead) in left_out {
        shown.push_str(&text[at..range.start]);
        shown.push_str(instead);
        at = range.end;
    }
    shown.push_str(text.get(at..end).unwrap_or_default());
    let line = shown.split_whitespace().collect::<Vec<_>>().join(" ");
    // What was written over several lines, on one.
    let line = line.replace("( ", "(").replace(", )", ")");
    let line = line.strip_suffix("=>").unwrap_or(&line);
    let line = line.trim_end_matches(['{', '=', ':', ';', ' ']);
    Some(match line.char_indices().nth(MAX_SIGNATURE) {
        None => line.to_owned(),
        Some((end, _)) => format!("{}...", line[..end].trim_end()),
    })
}

fn end_of_signature(node: Node<'_>, text: &str) -> usize {
    let start_of = |node: Node<'_>, field: &str| {
        let part = node.child_by_field_name(field);
        part.map(|p| p.start_byte())
    };
    let end = match node.kind() {
        "lexical_declaration" => {
            let first = node.named_child(0);
            let value = first.and_then(|d| d.child_by_field_name("value"));
            // `const total = (lines) => ...` is a function by another name.
            value.map(|value| match value.kind() {
                "arrow_function" | "function_expression" => {
                    start_of(value, "body").unwrap_or(value.start_byte())
                }
                _ => value.start_byte(),
            })
        }
        "macro_definition" => {
            let name = node.child_by_field_name("name");
            name.map(|n| n.end_byte())
        }
        "type_spec" | "type_alias" => {
            let brace = text[node.byte_range()].find('{');
            brace.map(|at| node.start_byte() + at)
        }
        _ => start_of(node, "body").or_else(|| start_of(node, "value")),
    };
    end.unwrap_or(node.end_byte())
}

/// Finds what a signature does without, before `end`: comments, annotations, and every value.
/// `false` when a mistake in the file, or too deep a nesting, hides where a value begins.
fn leave_out(
    node: Node<'_>,
    end: usize,
    nesting: usize,
    found: &mut Vec<(Range<usize>, &'static str)>,
) -> bool {
    if nesting > MAX_NESTING {
        return false;
    }
    let default = default_of(node).map(|value| value.id());
    for child in node.children(&mut node.walk()) {
        if child.start_byte() >= end {
            break;
        }
        if child.is_error() || child.is_missing() {
            return false;
        }
        if default == Some(child.id()) || is_literal(child) {
            found.push((child.byte_range(), "..."));
        } else if is_remark(child.kind()) {
            found.push((child.byte_range(), ""));
        } else if !leave_out(child, end, nesting + 1, found) {
            return false;
        }
    }
    true
}

/// The value that a parameter or a variable has when nobody gives it one.
fn default_of(node: Node<'_>) -> Option<Node<'_>> {
    match node.kind() {
        "default_parameter"
        | "typed_default_parameter"
        | "required_parameter"
        | "optional_parameter" => node.child_by_field_name("value"),
        "assignment_pattern" | "object_assignment_pattern" => node.child_by_field_name("right"),
        // A function has a signature of its own.
        "variable_declarator" => node
            .child_by_field_name("value")
            .filter(|v| !matches!(v.kind(), "arrow_function" | "function_expression")),
        _ => None,
    }
}

/// A value that stands in the file itself. `string` as the name of a type is no named node.
fn is_literal(node: Node<'_>) -> bool {
    let kind = node.kind();
    let others = [
        "string",
        "concatenated_string",
        "template_string",
        "template_literal_type",
        "number",
        "integer",
        "float",
        "regex",
    ];
    node.is_named() && (kind.ends_with("_literal") || others.contains(&kind))
}

/// Comments and annotations.
fn is_remark(kind: &str) -> bool {
    matches!(
        kind,
        "attribute_item"
            | "decorator"
            | "annotation"
            | "marker_annotation"
            | "comment"
            | "line_comment"
            | "block_comment"
    )
}

#[cfg(test)]
mod tests {
    use super::outline;

    /// The outline as text, two spaces for each depth.
    fn of(path: &str, text: &str) -> Vec<String> {
        let all = outline(path, text).into_iter();
        all.map(|d| format!("{}{}", "  ".repeat(d.depth), d.signature))
            .collect()
    }

    #[test]
    fn rust() {
        let text = r#"
//! Invoices.
use std::fmt;
/// A line.
#[derive(Debug, Clone)]
pub struct Line { pub cents: i64 }
pub struct Id(String);
pub(crate) const KEY: &str = "sk-very-secret";
pub type Lines = Vec<Line>;
macro_rules! cents { ($a:expr) => { $a } }
impl<T> fmt::Display for Total<T>
where
    T: Copy,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { fn inner() {} Ok(()) }
}
pub trait Tax { const RATE: i64 = 7; fn rate(&self) -> i64; }
pub mod money { pub fn round(cents: i64) -> i64 { cents } }
#[cfg(test)]
mod tests { fn helper() {} }
"#;
        assert_eq!(
            of("src/a.rs", text),
            [
                "pub struct Line",
                "pub struct Id",
                "pub(crate) const KEY: &str",
                "pub type Lines = Vec<Line>",
                "macro_rules! cents",
                "impl<T> fmt::Display for Total<T> where T: Copy,",
                "  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result",
                "pub trait Tax",
                "  const RATE: i64",
                "  fn rate(&self) -> i64",
                "pub mod money",
                "  pub fn round(cents: i64) -> i64",
            ]
        );
    }

    #[test]
    fn typescript() {
        let text = r#"
import { a } from "a";
export const TOKEN = "sk-very-secret";
export const total = (lines: Line[], key = "sk-very-secret"): number => { const x = 1; return x; };
/** An invoice. */
@Entity({ name: "invoices" })
export class Invoice extends Base {
  private secret = "sk-very-secret";
  constructor(readonly id: string) { super(); }
  @Get("/x") async send(to: string): Promise<void> {}
}
export interface Line { cents: number }
export type Kind = "a" | "b";
export default function main() {}
export enum Color { Red }
declare function ambient(a: string): void;
namespace Money { export function round(c: number) {} }
total([]);
"#;
        assert_eq!(
            of("src/a.ts", text),
            [
                "export const TOKEN",
                "export const total = (lines: Line[], key = ...): number",
                "export class Invoice extends Base",
                "  constructor(readonly id: string)",
                "  async send(to: string): Promise<void>",
                "export interface Line",
                "export type Kind",
                "export default function main()",
                "export enum Color",
                "declare function ambient(a: string): void",
                "namespace Money",
                "  export function round(c: number)",
            ]
        );
        let tsx = "export function Row({ a }: { a: string }) { return <b>{a}</b>; }";
        assert_eq!(
            of("Row.tsx", tsx),
            ["export function Row({ a }: { a: string })"]
        );
    }

    #[test]
    fn javascript_and_python() {
        let js =
            "class A { run(a = 'secret') {} }\nfunction* walk() {}\nconst f = function (a) { };";
        assert_eq!(
            of("a.mjs", js),
            [
                "class A",
                "  run(a = ...)",
                "function* walk()",
                "const f = function (a)"
            ]
        );
        let py = "\
KEY = 'secret'
@dataclass
class Invoice(Base):
    '''An invoice.'''
    @property
    def total(self, key: str = 'secret') -> int:
        def inner(): pass
        return 1
async def send(to, *, retry=3): ...
";
        assert_eq!(
            of("a.py", py),
            [
                "class Invoice(Base)",
                "  def total(self, key: str = ...) -> int",
                "async def send(to, *, retry=...)",
            ]
        );
    }

    #[test]
    fn java_and_go() {
        let java = r#"
package acme;
@Service("billing")
public class Invoices implements Store {
  private static final String KEY = "secret";
  @Override public Money total(@NotNull List<Line> lines) throws IOException { return null; }
  Invoices() {}
  enum Kind { A }
}
public record Line(int cents) {}
interface Store { Money total(List<Line> lines); }
"#;
        assert_eq!(
            of("A.java", java),
            [
                "public class Invoices implements Store",
                "  public Money total(List<Line> lines) throws IOException",
                "  Invoices()",
                "  enum Kind",
                "public record Line(int cents)",
                "interface Store",
                "  Money total(List<Line> lines)",
            ]
        );
        let go = "\
package billing
const Key = \"secret\"
type Line struct { Cents int }
type (
\tStore interface { Total() int }
\tID string
)
func (i *Invoice) Total(lines []Line) (int, error) { return 0, nil }
func New() *Invoice { return nil }
";
        assert_eq!(
            of("a.go", go),
            [
                "type Line struct",
                "type Store interface",
                "type ID string",
                "func (i *Invoice) Total(lines []Line) (int, error)",
                "func New() *Invoice",
            ]
        );
    }

    #[test]
    fn a_file_made_to_do_harm_ends_early() {
        // Each `declare` is a level of its own, and a stack has an end.
        let deep = format!("{}function a(): void;", "declare ".repeat(37_000));
        assert!(of("a.d.ts", &deep).is_empty());
        // Every `<` doubles the ways to read this: without an end it takes all memory.
        let many = "a<".repeat(150_000);
        assert!(of("A.java", &many).is_empty());
        let group = format!("package a\ntype (\n{})", "A int\n".repeat(5_000));
        assert_eq!(of("a.go", &group).len(), 40);
    }

    #[test]
    fn no_value_is_shown_wherever_it_stands() {
        for (path, text) in [
            ("a.ts", "function connect({ password = 'hunter2' }) {}"),
            (
                "a.tsx",
                "const Login = ({ apiKey = \"hunter2\" }: Props) => <b/>;",
            ),
            (
                "a.ts",
                "export const { password = \"hunter2\" } = process.env;",
            ),
            ("a.ts", "let client, password = \"hunter2\";"),
            ("a.py", "class A(Base, key='hunter2'): pass"),
            ("a.py", "def a(key: Literal['hunter2'] = 'hunter2'): pass"),
            ("a.js", "class A extends Client('hunter2') {}"),
            ("a.ts", "declare const KEY: \"hunter2\";"),
            (
                "a.ts",
                "export function a<T = \"hunter2\">(b: `hunter2`) {}",
            ),
            ("a.go", "package a\nfunc F(a struct{ B int `hunter2` }) {}"),
            (
                "a.ts",
                "export const KEY = \"hunter2\nexport function a() {}",
            ),
            ("a.py", "def a(pin=42): pass"),
        ] {
            let shown = of(path, text).join("\n");
            assert!(
                !shown.contains("hunter2") && !shown.contains("42"),
                "{text}: {shown}"
            );
        }
        let shown = of(
            "a.tsx",
            "const Login = ({ apiKey = \"x\", to }: Props) => <b/>;",
        );
        assert_eq!(shown, ["const Login = ({ apiKey = ..., to }: Props)"]);
    }

    #[test]
    fn a_file_that_is_strange_does_no_harm() {
        assert!(of("a.txt", "fn a() {}").is_empty());
        assert!(of("Makefile", "all:").is_empty());
        assert!(of("a.rs", "").is_empty());
        // Broken code still gives what can be read.
        assert_eq!(of("a.rs", "fn a() {}\nfn ( {{{"), ["fn a()"]);
        // Letters of several bytes, where a signature is cut.
        let long = format!("fn {}() {{}}", "é".repeat(400));
        let line = of("a.rs", &long).remove(0);
        assert_eq!(line.chars().count(), 163);
        assert!(line.ends_with("..."));
        // Deeper than anybody writes. Nothing may overflow the stack.
        let deep = format!(
            "fn a(x: {}u8{}) {{}}",
            "(".repeat(50_000),
            ")".repeat(50_000)
        );
        outline("a.rs", &deep);
        let many = "fn a() {}\n".repeat(500);
        assert_eq!(of("a.rs", &many).len(), 40);
    }
}
