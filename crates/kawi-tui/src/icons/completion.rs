use kawi_completion::CompletionKind;

use super::glyphs;
use super::Icon;

const TEXT: Icon = Icon::themed(glyphs::SYMBOL_TEXT);
const METHOD: Icon = Icon::themed(glyphs::SYMBOL_METHOD);
const FUNCTION: Icon = Icon::themed(glyphs::SYMBOL_FUNCTION);
const CLASS: Icon = Icon::themed(glyphs::SYMBOL_CLASS);
const FIELD: Icon = Icon::themed(glyphs::SYMBOL_FIELD);
const VARIABLE: Icon = Icon::themed(glyphs::SYMBOL_VARIABLE);
const INTERFACE: Icon = Icon::themed(glyphs::SYMBOL_INTERFACE);
const MODULE: Icon = Icon::themed(glyphs::SYMBOL_NAMESPACE);
const PROPERTY: Icon = Icon::themed(glyphs::SYMBOL_PROPERTY);
const UNIT: Icon = Icon::themed(glyphs::SYMBOL_RULER);
const VALUE: Icon = Icon::themed(glyphs::SYMBOL_MISC);
const ENUM: Icon = Icon::themed(glyphs::SYMBOL_ENUM);
const KEYWORD: Icon = Icon::themed(glyphs::SYMBOL_KEYWORD);
const SNIPPET: Icon = Icon::themed(glyphs::SYMBOL_SNIPPET);
const COLOR: Icon = Icon::themed(glyphs::SYMBOL_COLOR);
const FILE: Icon = Icon::themed(glyphs::SYMBOL_FILE);
const REFERENCE: Icon = Icon::themed(glyphs::REFERENCES);
const FOLDER: Icon = Icon::themed(glyphs::FOLDER_CODE);
const ENUM_MEMBER: Icon = Icon::themed(glyphs::SYMBOL_ENUM_MEMBER);
const CONSTANT: Icon = Icon::themed(glyphs::SYMBOL_CONSTANT);
const STRUCTURE: Icon = Icon::themed(glyphs::SYMBOL_STRUCTURE);
const EVENT: Icon = Icon::themed(glyphs::SYMBOL_EVENT);
const OPERATOR: Icon = Icon::themed(glyphs::SYMBOL_OPERATOR);
const TYPE_PARAMETER: Icon = Icon::themed(glyphs::SYMBOL_PARAMETER);

pub(super) fn for_kind(kind: CompletionKind) -> Icon {
    match kind {
        CompletionKind::Text => TEXT,
        CompletionKind::Method => METHOD,
        CompletionKind::Function => FUNCTION,
        CompletionKind::Constructor | CompletionKind::Class => CLASS,
        CompletionKind::Field => FIELD,
        CompletionKind::Variable => VARIABLE,
        CompletionKind::Interface => INTERFACE,
        CompletionKind::Module => MODULE,
        CompletionKind::Property => PROPERTY,
        CompletionKind::Unit => UNIT,
        CompletionKind::Value => VALUE,
        CompletionKind::Enum => ENUM,
        CompletionKind::Keyword => KEYWORD,
        CompletionKind::Snippet => SNIPPET,
        CompletionKind::Color => COLOR,
        CompletionKind::File => FILE,
        CompletionKind::Reference => REFERENCE,
        CompletionKind::Folder => FOLDER,
        CompletionKind::EnumMember => ENUM_MEMBER,
        CompletionKind::Constant => CONSTANT,
        CompletionKind::Struct => STRUCTURE,
        CompletionKind::Event => EVENT,
        CompletionKind::Operator => OPERATOR,
        CompletionKind::TypeParameter => TYPE_PARAMETER,
    }
}
