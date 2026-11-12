use crate::diagnostic::Severity;

/// One portability hint. The code is stable; the severity follows one rule:
/// [`Severity::Warning`] when the line silently runs differently (sent as
/// body text, ignored metadata that changes what is sent), [`Severity::Hint`]
/// when another diagnostic already flags the line or the difference is
/// harmless.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DialectHint {
    RestClientRequestVariable,
    RestClientGuid,
    RestClientProcessEnv,
    RestClientDotenv,
    RestClientDatetime,
    RestClientRandomIntRange,
    RestClientTimestampOffset,
    RestClientAadToken,
    RestClientPrompt,
    RestClientNote,
    RestClientPercentEncodedVariable,
    RestClientGraphqlHeader,
    RestClientFileBodyVariables,
    HttpYacScriptBlock,
    HttpYacAssertion,
    HttpYacExpression,
    HttpYacResponseReference,
    HttpYacPromptVariable,
    HttpYacRef,
    HttpYacImport,
    HttpYacLoop,
    HttpYacNoRejectUnauthorized,
    HttpYacDisabled,
    HttpYacMetadata,
    HttpYacGraphqlBody,
}

/// Which tool a signal points to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Origin {
    RestClient,
    HttpYac,
    /// REST Client syntax that httpYac also accepts for compatibility.
    Both,
}

impl DialectHint {
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::RestClientRequestVariable => "dialect.rest_client.request_variable",
            Self::RestClientGuid => "dialect.rest_client.guid",
            Self::RestClientProcessEnv => "dialect.rest_client.process_env",
            Self::RestClientDotenv => "dialect.rest_client.dotenv",
            Self::RestClientDatetime => "dialect.rest_client.datetime",
            Self::RestClientRandomIntRange => "dialect.rest_client.random_int_range",
            Self::RestClientTimestampOffset => "dialect.rest_client.timestamp_offset",
            Self::RestClientAadToken => "dialect.rest_client.aad_token",
            Self::RestClientPrompt => "dialect.rest_client.prompt",
            Self::RestClientNote => "dialect.rest_client.note",
            Self::RestClientPercentEncodedVariable => {
                "dialect.rest_client.percent_encoded_variable"
            }
            Self::RestClientGraphqlHeader => "dialect.rest_client.graphql_header",
            Self::RestClientFileBodyVariables => "dialect.rest_client.file_body_variables",
            Self::HttpYacScriptBlock => "dialect.httpyac.script_block",
            Self::HttpYacAssertion => "dialect.httpyac.assertion",
            Self::HttpYacExpression => "dialect.httpyac.expression",
            Self::HttpYacResponseReference => "dialect.httpyac.response_reference",
            Self::HttpYacPromptVariable => "dialect.httpyac.prompt_variable",
            Self::HttpYacRef => "dialect.httpyac.ref",
            Self::HttpYacImport => "dialect.httpyac.import",
            Self::HttpYacLoop => "dialect.httpyac.loop",
            Self::HttpYacNoRejectUnauthorized => "dialect.httpyac.no_reject_unauthorized",
            Self::HttpYacDisabled => "dialect.httpyac.disabled",
            Self::HttpYacMetadata => "dialect.httpyac.metadata",
            Self::HttpYacGraphqlBody => "dialect.httpyac.graphql_body",
        }
    }

    #[must_use]
    pub fn severity(self) -> Severity {
        match self {
            Self::RestClientGraphqlHeader
            | Self::RestClientFileBodyVariables
            | Self::HttpYacScriptBlock
            | Self::HttpYacAssertion
            | Self::HttpYacRef
            | Self::HttpYacImport
            | Self::HttpYacLoop
            | Self::HttpYacNoRejectUnauthorized
            | Self::HttpYacDisabled
            | Self::HttpYacGraphqlBody => Severity::Warning,
            _ => Severity::Hint,
        }
    }

    pub(super) fn origin(self) -> Origin {
        match self {
            Self::RestClientGuid
            | Self::RestClientProcessEnv
            | Self::RestClientDotenv
            | Self::RestClientDatetime
            | Self::RestClientRandomIntRange
            | Self::RestClientTimestampOffset
            | Self::RestClientFileBodyVariables => Origin::Both,
            Self::RestClientRequestVariable
            | Self::RestClientAadToken
            | Self::RestClientPrompt
            | Self::RestClientNote
            | Self::RestClientPercentEncodedVariable
            | Self::RestClientGraphqlHeader => Origin::RestClient,
            _ => Origin::HttpYac,
        }
    }
}
