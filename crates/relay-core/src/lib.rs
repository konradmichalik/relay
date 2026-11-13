//! Core of relay: parsing, environment resolution, HTTP execution and the
//! runner for `.http` files in the dialect of the `IntelliJ` HTTP Client.

pub mod auth;
pub mod curl;
pub mod diagnostic;
pub mod dialect;
pub mod diff;
pub mod edit;
pub mod engine;
pub mod env;
pub mod exchange;
pub mod history;
mod json_pointer;
pub mod paths;
pub mod report;
pub mod resolve;
pub mod runner;
pub mod script;
pub mod span;
pub mod spec;
pub mod syntax;
pub mod workspace;

pub use diagnostic::{Diagnostic, DiagnosticKind, Severity};
pub use exchange::{RequestOptions, ResolvedRequest, Response, Timings};
pub use span::{LineIndex, Position, Span, Spanned};
pub use syntax::{
    Body, BodyPart, Directive, DirectiveKind, Handler, HandlerKind, Header, InPlaceVariable,
    ParsedFile, Protocol, Request, RequestStatus, ResponseRedirect, Segment, SegmentKind, Url,
    VariableRef, parse_file,
};
