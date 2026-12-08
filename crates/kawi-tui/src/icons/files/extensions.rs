use super::super::{glyphs, rgb, Icon};

pub(in crate::icons) const EXTENSIONS: &[(&[&str], Icon)] = &[
    (&["rs"], Icon::colored(glyphs::RUST, rgb(0xDE, 0xA5, 0x84))),
    (
        &["py", "pyi", "pyw"],
        Icon::colored(glyphs::PYTHON, rgb(0xFF, 0xBC, 0x03)),
    ),
    (
        &["js", "mjs", "cjs"],
        Icon::colored(glyphs::JAVASCRIPT, rgb(0xF7, 0xDF, 0x1E)),
    ),
    (
        &["ts", "mts", "cts"],
        Icon::colored(glyphs::TYPESCRIPT, rgb(0x31, 0x78, 0xC6)),
    ),
    (
        &["jsx", "tsx"],
        Icon::colored(glyphs::REACT, rgb(0x61, 0xDA, 0xFB)),
    ),
    (&["go"], Icon::colored(glyphs::GO, rgb(0x00, 0xAD, 0xD8))),
    (
        &["java"],
        Icon::colored(glyphs::JAVA, rgb(0xED, 0x8B, 0x00)),
    ),
    (
        &["kt", "kts"],
        Icon::colored(glyphs::KOTLIN, rgb(0x7F, 0x52, 0xFF)),
    ),
    (
        &["swift"],
        Icon::colored(glyphs::SWIFT, rgb(0xF0, 0x51, 0x38)),
    ),
    (&["c", "h"], Icon::colored(glyphs::C, rgb(0x59, 0x9E, 0xFF))),
    (
        &["cpp", "cc", "cxx", "hpp", "hh", "hxx"],
        Icon::colored(glyphs::CPP, rgb(0x51, 0x9A, 0xBA)),
    ),
    (
        &["cs", "csx"],
        Icon::colored(glyphs::CSHARP, rgb(0x68, 0x21, 0x7A)),
    ),
    (
        &["rb", "erb", "gemspec"],
        Icon::colored(glyphs::RUBY, rgb(0xCC, 0x34, 0x2D)),
    ),
    (&["php"], Icon::colored(glyphs::PHP, rgb(0x77, 0x7B, 0xB4))),
    (&["lua"], Icon::colored(glyphs::LUA, rgb(0x51, 0xA0, 0xCF))),
    (
        &["sh", "bash", "zsh", "fish", "ksh"],
        Icon::colored(glyphs::SHELL, rgb(0x89, 0xE0, 0x51)),
    ),
    (
        &["ps1", "psm1"],
        Icon::colored(glyphs::POWERSHELL, rgb(0x53, 0x91, 0xFE)),
    ),
    (
        &["pl", "pm"],
        Icon::colored(glyphs::PERL, rgb(0x02, 0x98, 0xC3)),
    ),
    (
        &["r", "rmd"],
        Icon::colored(glyphs::R, rgb(0x27, 0x6D, 0xC3)),
    ),
    (
        &["dart"],
        Icon::colored(glyphs::DART, rgb(0x01, 0x75, 0xC2)),
    ),
    (
        &["ex", "exs"],
        Icon::colored(glyphs::ELIXIR, rgb(0x6E, 0x4A, 0x7E)),
    ),
    (
        &["erl", "hrl"],
        Icon::colored(glyphs::ERLANG, rgb(0xA9, 0x05, 0x33)),
    ),
    (
        &["hs", "lhs"],
        Icon::colored(glyphs::HASKELL, rgb(0x5D, 0x4F, 0x85)),
    ),
    (
        &["clj", "cljs", "cljc", "edn"],
        Icon::colored(glyphs::CLOJURE, rgb(0x58, 0x81, 0xD8)),
    ),
    (
        &["scala", "sc"],
        Icon::colored(glyphs::SCALA, rgb(0xDC, 0x32, 0x2F)),
    ),
    (&["zig"], Icon::colored(glyphs::ZIG, rgb(0xF7, 0xA4, 0x1D))),
    (&["nim"], Icon::colored(glyphs::NIM, rgb(0xFF, 0xE9, 0x53))),
    (
        &["sol"],
        Icon::colored(glyphs::SOLIDITY, rgb(0xAA, 0x67, 0x46)),
    ),
    (&["jl"], Icon::colored(glyphs::JULIA, rgb(0x95, 0x58, 0xB2))),
    (
        &["ml", "mli"],
        Icon::colored(glyphs::OCAML, rgb(0xEC, 0x68, 0x13)),
    ),
    (
        &["fs", "fsi"],
        Icon::colored(glyphs::FSHARP, rgb(0x37, 0x8B, 0xBA)),
    ),
    (
        &["groovy", "gvy"],
        Icon::colored(glyphs::GROOVY, rgb(0x42, 0x98, 0xB8)),
    ),
    (
        &["adb", "ads"],
        Icon::colored(glyphs::ADA, rgb(0x59, 0x9E, 0xFF)),
    ),
    (
        &["html", "htm"],
        Icon::colored(glyphs::HTML, rgb(0xE3, 0x4C, 0x26)),
    ),
    (&["css"], Icon::colored(glyphs::CSS, rgb(0x66, 0x33, 0x99))),
    (
        &["scss", "sass"],
        Icon::colored(glyphs::SASS, rgb(0xF5, 0x53, 0x85)),
    ),
    (
        &["less"],
        Icon::colored(glyphs::LESS, rgb(0x56, 0x3D, 0x7C)),
    ),
    (&["vue"], Icon::colored(glyphs::VUE, rgb(0x41, 0xB8, 0x83))),
    (
        &["svelte"],
        Icon::colored(glyphs::SVELTE, rgb(0xFF, 0x3E, 0x00)),
    ),
    (
        &["astro"],
        Icon::colored(glyphs::ASTRO, rgb(0xE2, 0x3F, 0x67)),
    ),
    (
        &["md", "markdown", "mdx"],
        Icon::colored(glyphs::MARKDOWN, rgb(0xDD, 0xDD, 0xDD)),
    ),
    (&["rst"], Icon::themed(glyphs::TEXT)),
    (
        &["json", "jsonc", "json5"],
        Icon::colored(glyphs::JSON, rgb(0xCB, 0xCB, 0x41)),
    ),
    (
        &["yaml", "yml"],
        Icon::colored(glyphs::YAML, rgb(0xCB, 0x17, 0x1E)),
    ),
    (
        &["toml"],
        Icon::colored(glyphs::TOML, rgb(0x9C, 0x42, 0x21)),
    ),
    (
        &["xml", "xsl", "xslt", "plist"],
        Icon::colored(glyphs::XML, rgb(0xE3, 0x79, 0x33)),
    ),
    (
        &["sql"],
        Icon::colored(glyphs::DATABASE, rgb(0x44, 0x79, 0xA1)),
    ),
    (
        &["db", "sqlite", "sqlite3"],
        Icon::colored(glyphs::SQLITE, rgb(0x4D, 0xB3, 0x3D)),
    ),
    (
        &["graphql", "gql"],
        Icon::colored(glyphs::GRAPHQL, rgb(0xE1, 0x00, 0x98)),
    ),
    (
        &["prisma"],
        Icon::colored(glyphs::PRISMA, rgb(0x5A, 0x67, 0xD8)),
    ),
    (
        &["ini", "cfg", "conf", "properties"],
        Icon::colored(glyphs::CONFIG, rgb(0x6D, 0x80, 0x86)),
    ),
    (
        &["env"],
        Icon::colored(glyphs::CONFIG, rgb(0xEC, 0xD5, 0x3F)),
    ),
    (
        &["lock"],
        Icon::colored(glyphs::LOCK, rgb(0x8A, 0x8A, 0x8A)),
    ),
    (&["log", "txt"], Icon::themed(glyphs::TEXT)),
    (
        &["csv", "tsv"],
        Icon::colored(glyphs::EXCEL, rgb(0x21, 0x73, 0x46)),
    ),
    (&["pdf"], Icon::colored(glyphs::PDF, rgb(0xB3, 0x0B, 0x00))),
    (
        &["doc", "docx", "odt", "rtf"],
        Icon::colored(glyphs::WORD, rgb(0x2B, 0x57, 0x9A)),
    ),
    (
        &["xls", "xlsx", "ods"],
        Icon::colored(glyphs::EXCEL, rgb(0x21, 0x73, 0x46)),
    ),
    (
        &["ppt", "pptx", "odp"],
        Icon::colored(glyphs::POWERPOINT, rgb(0xD2, 0x47, 0x26)),
    ),
    (
        &[
            "png", "jpg", "jpeg", "gif", "webp", "bmp", "tif", "tiff", "ico", "avif",
        ],
        Icon::colored(glyphs::IMAGE, rgb(0xA0, 0x74, 0xC4)),
    ),
    (
        &["svg"],
        Icon::colored(glyphs::IMAGE, rgb(0xFF, 0xB1, 0x3B)),
    ),
    (
        &["mp3", "wav", "flac", "ogg", "m4a", "aac"],
        Icon::colored(glyphs::AUDIO, rgb(0x00, 0xAF, 0xFF)),
    ),
    (
        &["mp4", "mkv", "mov", "avi", "webm"],
        Icon::colored(glyphs::VIDEO, rgb(0xFD, 0x97, 0x1F)),
    ),
    (
        &["zip", "tar", "gz", "tgz", "bz2", "xz", "7z", "rar", "zst"],
        Icon::colored(glyphs::ARCHIVE, rgb(0xEC, 0xA5, 0x17)),
    ),
    (
        &["wasm"],
        Icon::colored(glyphs::WASM, rgb(0x65, 0x4F, 0xF0)),
    ),
    (&["nix"], Icon::colored(glyphs::NIX, rgb(0x7E, 0xBA, 0xE4))),
    (
        &["cmake"],
        Icon::colored(glyphs::CMAKE, rgb(0x6D, 0x80, 0x86)),
    ),
    (
        &["gradle"],
        Icon::colored(glyphs::GRADLE, rgb(0x6D, 0x80, 0x86)),
    ),
    (
        &["tf", "tfvars", "hcl"],
        Icon::colored(glyphs::TERRAFORM, rgb(0x7B, 0x42, 0xBC)),
    ),
    (&["mk"], Icon::colored(glyphs::MAKE, rgb(0x6D, 0x80, 0x86))),
    (
        &["bat", "cmd"],
        Icon::colored(glyphs::SHELL, rgb(0x4D, 0x5A, 0x5E)),
    ),
    (
        &["asm", "s"],
        Icon::colored(glyphs::CONFIG, rgb(0x6D, 0x80, 0x86)),
    ),
    (&["vim"], Icon::themed(glyphs::CONFIG)),
    (&["tex"], Icon::themed(glyphs::TEXT)),
];
