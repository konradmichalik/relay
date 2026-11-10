// XML bodies as a read-only DOM `Document` (M1-11). Evaluated before the prelude; the prelude
// calls the returned factory with its `unsupported` reporter and gets `parseXml(text)`.
//
// A non-validating parser for well-formed XML: elements, attributes, text, CDATA, comments,
// predefined and numeric character references. The XML declaration, processing instructions
// and the DOCTYPE are skipped; entities declared in a DTD are not expanded. Anything else
// throws, and the prelude keeps the body as text.
//
// The DOM members are those `ijhttp` 2025.2 offers. Node state lives in a WeakMap, so
// `JSON.stringify(node)` gives `{}` as there and never meets a cycle.
(function () {
  "use strict";

  return function makeXml(unsupported) {
    const ELEMENT = 1;
    const TEXT = 3;
    const CDATA = 4;
    const COMMENT = 8;
    const DOCUMENT = 9;

    const ENTITIES = Object.assign(Object.create(null), {
      lt: "<", gt: ">", amp: "&", quot: "\"", apos: "'",
    });
    const nodes = new WeakMap();

    function nodeList(items) {
      const list = items.slice();
      Object.defineProperty(list, "item", { value: (index) => list[index] ?? null });
      return list;
    }

    function descendants(node, keep, out) {
      for (const child of nodes.get(node).children) {
        if (keep(child)) out.push(child);
        descendants(child, keep, out);
      }
      return out;
    }

    function byTagName(node, name) {
      const wanted = String(name);
      return nodeList(descendants(node, (child) => {
        const data = nodes.get(child);
        return data.type === ELEMENT && (wanted === "*" || data.name === wanted);
      }, []));
    }

    function sibling(node, step) {
      const parent = nodes.get(node).parent;
      if (parent === null) return null;
      const children = nodes.get(parent).children;
      return children[children.indexOf(node) + step] ?? null;
    }

    class XmlNode {
      get nodeType() { return nodes.get(this).type; }
      get nodeName() { return nodes.get(this).name; }
      get nodeValue() { return nodes.get(this).value; }
      get parentNode() { return nodes.get(this).parent; }
      get ownerDocument() { return nodes.get(this).document; }
      get childNodes() { return nodeList(nodes.get(this).children); }
      get firstChild() { return nodes.get(this).children[0] ?? null; }
      get lastChild() { return nodes.get(this).children.at(-1) ?? null; }
      get nextSibling() { return sibling(this, 1); }
      get previousSibling() { return sibling(this, -1); }
      get textContent() {
        const data = nodes.get(this);
        if (data.type === DOCUMENT) return null;
        if (data.type !== ELEMENT) return data.value;
        const isText = (child) => [TEXT, CDATA].includes(nodes.get(child).type);
        return descendants(this, isText, []).map((child) => nodes.get(child).value).join("");
      }
    }

    class XmlElement extends XmlNode {
      get tagName() { return nodes.get(this).name; }
      getAttribute(name) {
        const attributes = nodes.get(this).attributes;
        const key = String(name);
        return Object.hasOwn(attributes, key) ? attributes[key] : null;
      }
      getElementsByTagName(name) { return byTagName(this, name); }
    }

    class XmlDocument extends XmlNode {
      get documentElement() {
        return nodes.get(this).children.find((child) => nodes.get(child).type === ELEMENT) ?? null;
      }
      getElementsByTagName(name) { return byTagName(this, name); }
      getElementById(id) {
        const wanted = String(id);
        const found = descendants(this, (child) => {
          const data = nodes.get(child);
          return data.type === ELEMENT && data.attributes.id === wanted;
        }, []);
        return found[0] ?? null;
      }
      querySelector() { return unsupported("response.body.querySelector"); }
    }

    function create(Kind, type, name, value, parent, attributes) {
      const node = new Kind();
      const document = parent === null ? node : nodes.get(parent).document;
      nodes.set(node, { type, name, value, parent, document, attributes, children: [] });
      if (parent !== null) nodes.get(parent).children.push(node);
      return node;
    }

    function fail(message) {
      throw new SyntaxError("invalid XML: " + message);
    }

    function decode(text) {
      return text.replace(/&([^;&]*);|&/g, (match, reference) => {
        if (reference === undefined) fail("bare &");
        if (reference[0] === "#") {
          const hex = reference[1] === "x";
          const digits = reference.slice(hex ? 2 : 1);
          const code = parseInt(digits, hex ? 16 : 10);
          const valid = /^[0-9a-fA-F]+$/.test(digits) && (hex || /^\d+$/.test(digits));
          if (!valid || !(code > 0 && code <= 0x10ffff)) fail("bad character reference");
          return String.fromCodePoint(code);
        }
        if (!(reference in ENTITIES)) fail("unknown entity &" + reference + ";");
        return ENTITIES[reference];
      });
    }

    const NAME = /[^\s<>\/=!?"']+/y;
    const ATTRIBUTE = /\s+([^\s<>\/=!?"']+)\s*=\s*(?:"([^"<]*)"|'([^'<]*)')/y;
    const SPACE = /\s*/y;

    function match(pattern, text, position) {
      pattern.lastIndex = position;
      return pattern.exec(text);
    }

    function parseXml(text) {
      const document = create(XmlDocument, DOCUMENT, "#document", null, null, null);
      let parent = document;
      let position = text.charCodeAt(0) === 0xfeff ? 1 : 0;

      function until(marker, from) {
        const end = text.indexOf(marker, from);
        if (end < 0) fail("missing " + marker);
        return end;
      }

      function addText(raw) {
        if (parent === document) {
          if (raw.trim() !== "") fail("text outside the root element");
          return;
        }
        create(XmlNode, TEXT, "#text", decode(raw), parent, null);
      }

      function startTag() {
        const name = match(NAME, text, position + 1);
        if (name === null) fail("missing element name");
        if (parent === document && document.documentElement !== null) fail("second root element");
        const attributes = Object.create(null);
        position += 1 + name[0].length;
        for (let attribute; (attribute = match(ATTRIBUTE, text, position)) !== null;) {
          if (attribute[1] in attributes) fail("duplicate attribute " + attribute[1]);
          attributes[attribute[1]] = decode(attribute[2] ?? attribute[3]);
          position += attribute[0].length;
        }
        position += match(SPACE, text, position)[0].length;
        const element = create(XmlElement, ELEMENT, name[0], null, parent, attributes);
        if (text.startsWith("/>", position)) {
          position += 2;
        } else if (text[position] === ">") {
          position += 1;
          parent = element;
        } else {
          fail("malformed start tag <" + name[0]);
        }
      }

      function endTag() {
        const end = until(">", position);
        const name = text.slice(position + 2, end).trim();
        if (parent === document || nodes.get(parent).name !== name) fail("unexpected </" + name + ">");
        parent = nodes.get(parent).parent;
        position = end + 1;
      }

      function skipDoctype() {
        const close = until(">", position);
        const subset = text.indexOf("[", position);
        position = subset >= 0 && subset < close ? until(">", until("]", subset)) + 1 : close + 1;
      }

      while (position < text.length) {
        if (text[position] !== "<") {
          const end = text.indexOf("<", position);
          const stop = end < 0 ? text.length : end;
          addText(text.slice(position, stop));
          position = stop;
        } else if (text.startsWith("<!--", position)) {
          const end = until("-->", position + 4);
          if (parent !== document) create(XmlNode, COMMENT, "#comment", text.slice(position + 4, end), parent, null);
          position = end + 3;
        } else if (text.startsWith("<![CDATA[", position)) {
          if (parent === document) fail("CDATA outside the root element");
          const end = until("]]>", position + 9);
          create(XmlNode, CDATA, "#cdata-section", text.slice(position + 9, end), parent, null);
          position = end + 3;
        } else if (text.startsWith("<?", position)) {
          position = until("?>", position + 2) + 2;
        } else if (text.startsWith("<!DOCTYPE", position)) {
          skipDoctype();
        } else if (text.startsWith("</", position)) {
          endTag();
        } else {
          startTag();
        }
      }
      if (parent !== document) fail("unclosed <" + nodes.get(parent).name + ">");
      if (document.documentElement === null) fail("no root element");
      return document;
    }

    return parseXml;
  };
})()
