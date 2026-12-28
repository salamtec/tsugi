use std::path::Path;
use tree_sitter::Language;

pub struct LangSpec {
    pub id: &'static str,
    pub exts: &'static [&'static str],
    pub language: fn() -> Language,
    pub fn_kinds: &'static [&'static str],
    pub branch_kinds: &'static [&'static str],
    pub flat_branch_kinds: &'static [&'static str],
    pub bool_ops: &'static [&'static str],
    pub trivia_kinds: &'static [&'static str],
    pub import_prefixes: &'static [&'static str],
}

fn rust_lang() -> Language {
    tree_sitter_rust::LANGUAGE.into()
}

fn python_lang() -> Language {
    tree_sitter_python::LANGUAGE.into()
}

fn ts_lang() -> Language {
    tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into()
}

fn tsx_lang() -> Language {
    tree_sitter_typescript::LANGUAGE_TSX.into()
}

#[cfg(feature = "lang-go")]
fn go_lang() -> Language {
    tree_sitter_go::LANGUAGE.into()
}

#[cfg(feature = "lang-c")]
fn c_lang() -> Language {
    tree_sitter_c::LANGUAGE.into()
}

#[cfg(feature = "lang-cpp")]
fn cpp_lang() -> Language {
    tree_sitter_cpp::LANGUAGE.into()
}

pub const LANG_SPECS: &[LangSpec] = &[
    LangSpec {
        id: "rust",
        exts: &["rs"],
        language: rust_lang,
        fn_kinds: &["function_item", "closure_expression"],
        branch_kinds: &[
            "if_expression",
            "for_expression",
            "while_expression",
            "loop_expression",
            "match_expression",
        ],
        flat_branch_kinds: &["else_clause"],
        bool_ops: &["&&", "||"],
        trivia_kinds: &["line_comment", "block_comment", "attribute_item"],
        import_prefixes: &["//!", "use ", "pub use "],
    },
    LangSpec {
        id: "python",
        exts: &["py"],
        language: python_lang,
        fn_kinds: &["function_definition", "lambda"],
        branch_kinds: &[
            "if_statement",
            "for_statement",
            "while_statement",
            "conditional_expression",
            "match_statement",
            "try_statement",
        ],
        flat_branch_kinds: &["else_clause", "elif_clause", "except_clause"],
        bool_ops: &["and", "or"],
        trivia_kinds: &["comment", "decorator"],
        import_prefixes: &["#", "import ", "from "],
    },
    LangSpec {
        id: "typescript",
        exts: &["ts"],
        language: ts_lang,
        fn_kinds: &[
            "function_declaration",
            "method_definition",
            "arrow_function",
            "function_expression",
        ],
        branch_kinds: &[
            "if_statement",
            "for_statement",
            "while_statement",
            "do_statement",
            "switch_statement",
            "ternary_expression",
            "try_statement",
        ],
        flat_branch_kinds: &["else_clause", "catch_clause"],
        bool_ops: &["&&", "||", "??"],
        trivia_kinds: &["comment", "decorator"],
        import_prefixes: &["import ", "export "],
    },
    LangSpec {
        id: "tsx",
        exts: &["tsx", "js", "jsx", "mjs", "cjs"],
        language: tsx_lang,
        fn_kinds: &[
            "function_declaration",
            "method_definition",
            "arrow_function",
            "function_expression",
        ],
        branch_kinds: &[
            "if_statement",
            "for_statement",
            "while_statement",
            "do_statement",
            "switch_statement",
            "ternary_expression",
            "try_statement",
        ],
        flat_branch_kinds: &["else_clause", "catch_clause"],
        bool_ops: &["&&", "||", "??"],
        trivia_kinds: &["comment", "decorator"],
        import_prefixes: &["import ", "export "],
    },
    #[cfg(feature = "lang-go")]
    LangSpec {
        id: "go",
        exts: &["go"],
        language: go_lang,
        fn_kinds: &["function_declaration", "method_declaration", "func_literal"],
        branch_kinds: &[
            "if_statement",
            "for_statement",
            "expression_switch_statement",
            "type_switch_statement",
            "select_statement",
        ],
        flat_branch_kinds: &["else_clause"],
        bool_ops: &["&&", "||"],
        trivia_kinds: &["comment"],
        import_prefixes: &["package ", "import "],
    },
    #[cfg(feature = "lang-c")]
    LangSpec {
        id: "c",
        exts: &["c", "h"],
        language: c_lang,
        fn_kinds: &["function_definition"],
        branch_kinds: &[
            "if_statement",
            "for_statement",
            "while_statement",
            "do_statement",
            "switch_statement",
            "conditional_expression",
        ],
        flat_branch_kinds: &["else_clause"],
        bool_ops: &["&&", "||"],
        trivia_kinds: &["comment"],
        import_prefixes: &["#include "],
    },
    #[cfg(feature = "lang-cpp")]
    LangSpec {
        id: "cpp",
        exts: &["cc", "cpp", "cxx", "hh", "hpp", "hxx"],
        language: cpp_lang,
        fn_kinds: &["function_definition", "lambda_expression"],
        branch_kinds: &[
            "if_statement",
            "for_statement",
            "for_range_loop",
            "while_statement",
            "do_statement",
            "switch_statement",
            "conditional_expression",
            "try_statement",
        ],
        flat_branch_kinds: &["else_clause", "catch_clause"],
        bool_ops: &["&&", "||"],
        trivia_kinds: &["comment"],
        import_prefixes: &["#include "],
    },
];

pub fn lang_for_path(path: &Path) -> Option<&'static LangSpec> {
    let ext = path.extension()?.to_str()?;
    LANG_SPECS.iter().find(|spec| spec.exts.contains(&ext))
}
