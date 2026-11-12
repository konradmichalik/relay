// Reading the self-contained schemas the core hands over (`Spec::bundle_schema`): `$ref`s point to
// `#/$defs/<name>` of the same root. Used by the docs tab, the body hover and completion, so all
// three describe a field the same way. Only what display needs: no validation (that is M6).
import type { JsonSchema, SpecMediaType, SpecResponse } from '../ipc/spec-contract';

/** A `$ref` chain longer than this is treated as a cycle. */
const MAX_REF_HOPS = 16;

/** The root keeps `$defs`; every lookup inside a bundled schema needs it. */
export interface Bundled {
  root: JsonSchema;
}

export function isSchema(value: unknown): value is JsonSchema {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

/** The component name of a `#/$defs/Name` (or `#/components/schemas/Name`) reference. */
export function refName(schema: JsonSchema): string | null {
  const ref = schema.$ref;
  if (typeof ref !== 'string') return null;
  const name = ref.split('/').pop();
  return name ? decodeURIComponent(name.replace(/~1/g, '/').replace(/~0/g, '~')) : null;
}

function lookup(root: JsonSchema, ref: string): JsonSchema | null {
  if (!ref.startsWith('#/')) return null;
  let node: unknown = root;
  for (const raw of ref.slice(2).split('/')) {
    const key = decodeURIComponent(raw).replace(/~1/g, '/').replace(/~0/g, '~');
    node = isSchema(node) ? node[key] : undefined;
  }
  return isSchema(node) ? node : null;
}

/** Follows `$ref`s to the schema they end at, with the last component name on the way. */
export function deref(schema: JsonSchema, root: JsonSchema): { schema: JsonSchema; name: string | null } {
  let current = schema;
  let name: string | null = null;
  for (let hop = 0; hop < MAX_REF_HOPS && typeof current.$ref === 'string'; hop++) {
    name = refName(current) ?? name;
    const target = lookup(root, current.$ref);
    if (!target) break;
    current = target;
  }
  return { schema: current, name };
}

function types(schema: JsonSchema): string[] {
  const type = schema.type;
  if (typeof type === 'string') return [type];
  if (Array.isArray(type)) return type.filter((entry): entry is string => typeof entry === 'string');
  if (isSchema(schema.properties)) return ['object'];
  if (schema.items !== undefined) return ['array'];
  return [];
}

function variants(schema: JsonSchema): JsonSchema[] | null {
  for (const key of ['oneOf', 'anyOf'] as const) {
    const list = schema[key];
    if (Array.isArray(list)) return list.filter(isSchema);
  }
  return null;
}

/** `string`, `integer (int64)`, `array<Book>`, `Book`, `Shelf | null`; a short label for one schema. */
export function typeLabel(schema: JsonSchema, root: JsonSchema, depth = 0): string {
  const { schema: target, name } = deref(schema, root);
  const nullable = target.nullable === true;
  const suffix = nullable ? ' | null' : '';
  const alternatives = variants(target);
  if (alternatives && depth < 3) {
    return alternatives.map((variant) => typeLabel(variant, root, depth + 1)).join(' | ') + suffix;
  }
  const listed = types(target);
  if (listed.includes('array') && depth < 3) {
    const items = isSchema(target.items) ? typeLabel(target.items, root, depth + 1) : 'unknown';
    return `array<${items}>${suffix}`;
  }
  if (name && (listed.length === 0 || listed.includes('object'))) return name + suffix;
  if (listed.length === 0) return (Array.isArray(target.allOf) ? (name ?? 'object') : 'any') + suffix;
  const format = typeof target.format === 'string' ? ` (${target.format})` : '';
  return listed.join(' | ') + format + suffix;
}

export interface ObjectShape {
  properties: Record<string, JsonSchema>;
  required: string[];
  /** The component the properties come from, for "source schema". */
  name: string | null;
  /** `additionalProperties` allows keys that are not listed. */
  open: boolean;
}

/** Properties of an object schema, `allOf` parts merged in; `null` for a schema that is no object. */
export function objectShape(schema: JsonSchema, root: JsonSchema, depth = 0): ObjectShape | null {
  const { schema: target, name } = deref(schema, root);
  // Most specs leave `additionalProperties` out although they list every key; reading that as
  // "closed" is what lets the hover point out undocumented keys.
  const shape: ObjectShape = { properties: {}, required: [], name, open: target.additionalProperties === true || isSchema(target.additionalProperties) };
  let found = isSchema(target.properties) || types(target).includes('object');
  if (isSchema(target.properties)) {
    for (const [key, value] of Object.entries(target.properties)) {
      if (isSchema(value)) shape.properties[key] = value;
    }
  }
  if (Array.isArray(target.required)) {
    shape.required.push(...target.required.filter((key): key is string => typeof key === 'string'));
  }
  if (Array.isArray(target.allOf) && depth < 8) {
    for (const part of target.allOf.filter(isSchema)) {
      const merged = objectShape(part, root, depth + 1);
      if (!merged) continue;
      found = true;
      Object.assign(shape.properties, merged.properties);
      shape.required.push(...merged.required);
      shape.name ??= merged.name;
      shape.open ||= merged.open;
    }
  }
  if (!found) return null;
  // A free-form `type: object` documents no keys, so none of its keys is "not in the schema".
  return Object.keys(shape.properties).length === 0 ? { ...shape, open: true } : shape;
}

/** The object to list fields of: the schema itself, or the first object variant of `oneOf`/`anyOf` (a nullable object). */
export function objectVariant(schema: JsonSchema, root: JsonSchema): JsonSchema | null {
  if (objectShape(schema, root)) return schema;
  return variants(deref(schema, root).schema)?.find((variant) => objectShape(variant, root) !== null) ?? null;
}

/** The schema of one step into `schema`: a property by key, the items by index. */
export function childSchema(schema: JsonSchema, root: JsonSchema, step: string | number): JsonSchema | null {
  const { schema: target } = deref(schema, root);
  const alternatives = variants(target);
  if (alternatives) {
    for (const variant of alternatives) {
      const child = childSchema(variant, root, step);
      if (child) return child;
    }
    return null;
  }
  if (typeof step === 'number') {
    if (isSchema(target.items)) return target.items;
    return null;
  }
  const shape = objectShape(target, root);
  if (!shape) return null;
  if (shape.properties[step]) return shape.properties[step];
  return isSchema(target.additionalProperties) ? target.additionalProperties : null;
}

export interface FieldInfo {
  name: string;
  type: string;
  required: boolean;
  deprecated: boolean;
  description: string | null;
  /** The component schema the field is declared in (`Book`), `null` for inline objects. */
  source: string | null;
  enumValues: unknown[];
}

/** The field a key path ends at; `unknown` when the parent is documented but lacks the key. */
export type FieldLookup = { kind: 'field'; info: FieldInfo } | { kind: 'unknown'; name: string; source: string | null } | null;

/**
 * Describes the key at the end of `path` (`['items', 0, 'title']`). `null` when the path leaves
 * the documented part, so nothing is claimed about data the schema does not describe.
 */
export function fieldAt(schema: JsonSchema, root: JsonSchema, path: readonly (string | number)[]): FieldLookup {
  const key = path[path.length - 1];
  if (typeof key !== 'string') return null;
  let parent: JsonSchema | null = schema;
  for (const step of path.slice(0, -1)) {
    parent = parent && childSchema(parent, root, step);
    if (!parent) return null;
  }
  const shape = objectShape(parent, root) ?? objectShapeOfVariants(parent, root, key);
  if (!shape) return null;
  const property = shape.properties[key];
  if (!property) {
    return shape.open ? null : { kind: 'unknown', name: key, source: shape.name };
  }
  const { schema: target } = deref(property, root);
  const description = stringOf(property.description) ?? stringOf(target.description);
  return {
    kind: 'field',
    info: {
      name: key,
      type: typeLabel(property, root),
      required: shape.required.includes(key),
      deprecated: property.deprecated === true || target.deprecated === true,
      description,
      source: shape.name,
      enumValues: enumOf(property, root),
    },
  };
}

/** For `oneOf` parents: the first variant that declares `key`, else the first object variant. */
function objectShapeOfVariants(schema: JsonSchema, root: JsonSchema, key: string): ObjectShape | null {
  const alternatives = variants(deref(schema, root).schema);
  if (!alternatives) return null;
  const shapes = alternatives.map((variant) => objectShape(variant, root)).filter((shape): shape is ObjectShape => shape !== null);
  return shapes.find((shape) => key in shape.properties) ?? shapes[0] ?? null;
}

function stringOf(value: unknown): string | null {
  return typeof value === 'string' && value.trim() !== '' ? value : null;
}

/** `enum` values, also of array items, one `$ref` chain followed. */
export function enumOf(schema: JsonSchema, root: JsonSchema): unknown[] {
  const { schema: target } = deref(schema, root);
  if (Array.isArray(target.enum)) return target.enum;
  if (isSchema(target.items)) {
    const items = deref(target.items, root).schema;
    if (Array.isArray(items.enum)) return items.enum;
  }
  return [];
}

/** The documented response for `status`: exact code, then the `2XX` range, then `default`. */
export function responseFor(responses: readonly SpecResponse[], status: number): SpecResponse | null {
  const code = String(status);
  return (
    responses.find((response) => response.status === code) ??
    responses.find((response) => response.status.length === 3 && response.status.slice(1).toUpperCase() === 'XX' && response.status[0] === code[0]) ??
    responses.find((response) => response.status === 'default') ??
    null
  );
}

/** The JSON media type of a body (`application/json`, `*+json`), else the only one listed. */
export function jsonContent(content: readonly SpecMediaType[]): SpecMediaType | null {
  return (
    content.find((media) => /^application\/(.+\+)?json\b/i.test(media.mediaType)) ??
    content.find((media) => media.mediaType === '*/*') ??
    (content.length === 1 ? content[0] : null)
  );
}

/**
 * An example body: the documented example when there is one, otherwise a skeleton with the
 * required keys (all keys when none are required), so "create request" inserts something useful.
 */
export function exampleBody(media: SpecMediaType): unknown {
  if (media.examples.length > 0) return media.examples[0].value;
  if (!media.schema) return {};
  return skeleton(media.schema, media.schema, 0);
}

function skeleton(schema: JsonSchema, root: JsonSchema, depth: number): unknown {
  const { schema: target } = deref(schema, root);
  if (target.example !== undefined) return target.example;
  if (target.default !== undefined) return target.default;
  const values = enumOf(target, root);
  if (values.length > 0 && !types(target).includes('array')) return values[0];
  const alternatives = variants(target);
  if (alternatives && alternatives.length > 0) return skeleton(alternatives[0], root, depth + 1);
  const listed = types(target);
  if (listed.includes('array')) {
    return depth < 4 && isSchema(target.items) ? [skeleton(target.items, root, depth + 1)] : [];
  }
  const shape = objectShape(target, root);
  if (shape) {
    if (depth >= 4) return {};
    const keys = shape.required.length > 0 ? shape.required : Object.keys(shape.properties);
    return Object.fromEntries(keys.filter((key) => shape.properties[key]).map((key) => [key, skeleton(shape.properties[key], root, depth + 1)]));
  }
  if (listed.includes('integer') || listed.includes('number')) return 0;
  if (listed.includes('boolean')) return false;
  if (listed.includes('null')) return null;
  return '';
}
