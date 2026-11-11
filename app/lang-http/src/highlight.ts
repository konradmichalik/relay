import { styleTags, Tag, tags as t } from '@lezer/highlight';

/**
 * Method tags by effect (concept §6.4). Each derives from `keyword`, so a
 * generic theme still colours them; the app styles the three tiers apart.
 */
export const httpTags = {
  readMethod: Tag.define(t.keyword),
  writeMethod: Tag.define(t.keyword),
  destructiveMethod: Tag.define(t.keyword),
};

export const httpHighlighting = styleTags({
  ReadMethod: httpTags.readMethod,
  WriteMethod: httpTags.writeMethod,
  DestructiveMethod: httpTags.destructiveMethod,
  UrlText: t.url,
  HttpVersion: t.meta,
  Variable: t.special(t.variableName),
  VariableDefinitionName: t.definition(t.variableName),
  SeparatorMark: t.contentSeparator,
  RequestTitle: t.heading,
  LineComment: t.lineComment,
  DirectiveMark: t.lineComment,
  DirectiveName: t.annotation,
  RequestName: t.labelName,
  DirectiveValue: t.literal,
  HeaderName: t.propertyName,
  MultipartBoundary: t.contentSeparator,
  'PreRequestMark ResponseMark RedirectMark ReferenceMark IncludeMark': t.operator,
  'ScriptOpen ScriptClose': t.processingInstruction,
  PathText: t.link,
  Invalid: t.invalid,
});
