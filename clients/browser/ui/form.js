// A form drawn from a JSON Schema: a provider's settings, or what a vault asks for on the way to being unlocked. What
// each field means is the provider's to say; nothing here knows one from another.

const make = (name, set = {}, ...inside) => {
  const element = Object.assign(document.createElement(name), set);
  element.append(...inside);
  return element;
};

const secret = (field) => Boolean(field["x-sensitive"] || field.writeOnly);

function kindOf(field) {
  const types = [field.type ?? field.anyOf?.map(({ type }) => type) ?? "string"].flat();
  return types.find((type) => type !== "null");
}

function control(field) {
  if (kindOf(field) === "boolean") return make("input", { type: "checkbox", checked: Boolean(field.default) });
  if (field.enum) {
    const choices = field.enum.map((each) => make("option", { value: each, textContent: each }));
    return make("select", { value: field.default ?? "" }, ...(field.default ? [] : [make("option")]), ...choices);
  }
  const number = ["integer", "number"].includes(kindOf(field));
  const type = secret(field) ? "password" : number ? "number" : "text";
  return make("input", { type, autocomplete: "off", spellcheck: false, placeholder: field.default ?? "" });
}

function given(field, input) {
  if (input.type === "checkbox") return input.checked === Boolean(field.default) ? undefined : input.checked;
  const text = input.type === "password" ? input.value : input.value.trim();
  if (!text) return undefined;
  return input.type === "number" ? Number(text) : text;
}

/**
 * Draws `schema` into `place` with `values` in it, and gives a function that reads it: only what was filled in. With
 * `secrets` false a field for one is left out.
 */
export function drawForm(place, schema, { values = {}, secrets = true } = {}) {
  const required = schema?.required ?? [];
  const fields = Object.entries(schema?.properties ?? {})
    // What the browser fills in itself has a use of its own there.
    .filter(([, field]) => (secrets || !secret(field)) && field["x-guacara-use"] !== "installation_id")
    .sort(([, a], [, b]) => (a["x-order"] ?? 1000) - (b["x-order"] ?? 1000));
  const inputs = new Map();
  const draw = ([key, field]) => {
    const input = control(field);
    input.name = key;
    input.required = required.includes(key) && input.type !== "checkbox";
    if (values[key] !== undefined) input[input.type === "checkbox" ? "checked" : "value"] = values[key];
    inputs.set(key, [field, input]);
    const title = make("span", { textContent: field.title ?? key });
    const { description } = field;
    const help = description ? [make("small", { className: "muted", textContent: description })] : [];
    return input.type === "checkbox"
      ? make("label", { className: "check" }, input, title, ...help)
      : make("label", {}, title, input, ...help);
  };
  const plain = fields.filter(([, field]) => !field["x-advanced"]);
  const more = fields.filter(([, field]) => field["x-advanced"]);
  place.replaceChildren(...plain.map(draw));
  if (more.length) {
    place.append(make("details", {}, make("summary", { textContent: "More settings" }), ...more.map(draw)));
  }
  return () => {
    const read = {};
    for (const [key, [field, input]] of inputs) {
      const value = given(field, input);
      if (value !== undefined) read[key] = value;
    }
    return read;
  };
}
