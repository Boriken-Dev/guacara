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

/** A new password is typed twice: a slip in it would lock the person out. */
function again(first) {
  const second = make("input", { type: "password", autocomplete: "off", required: first.required });
  const compare = () => second.setCustomValidity(first.value === second.value ? "" : "The two are not the same.");
  first.addEventListener("input", compare);
  second.addEventListener("input", compare);
  return make("label", {}, make("span", { textContent: "The same again" }), second);
}

function given(field, input) {
  if (input.type === "checkbox") return input.checked === Boolean(field.default) ? undefined : input.checked;
  const text = input.type === "password" ? input.value : input.value.trim();
  if (!text) return undefined;
  return input.type === "number" ? Number(text) : text;
}

/** What the browser has or does by itself: an id, its own key, the check of a certificate, and the making of a file. */
const own = ["installation_id", "machine_identity", "machine_certificate", "makes_store"];

/** The setting that names the file a vault is kept in, which here is the browser's to name. */
const isFile = ([, field]) => field.format === "new-file-path";
export const fileSetting = (schema) => Object.entries(schema?.properties ?? {}).find(isFile)?.[0];

/** The name of the setting that `use` is said of, if there is one. */
export const settingFor = (schema, use) =>
  Object.entries(schema?.properties ?? {}).find(([, field]) => field["x-guacara-use"] === use)?.[0];

/**
 * Draws `schema` into `place` with `values` in it, and gives a function that reads it: only what was filled in. With
 * `secrets` false a field for one is left out.
 */
export function drawForm(place, schema, { values = {}, secrets = true } = {}) {
  const required = schema?.required ?? [];
  const fields = Object.entries(schema?.properties ?? {})
    .filter((each) => (secrets || !secret(each[1])) && !own.includes(each[1]["x-guacara-use"]) && !isFile(each))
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
    if (input.type === "checkbox") return [make("label", { className: "check" }, input, title, ...help)];
    const label = make("label", {}, title, input, ...help);
    return field.format === "new-password" ? [label, again(input)] : [label];
  };
  // A machine's id comes of pairing with it: typed only by who has it already.
  const later = ([, field]) => field["x-advanced"] || field["x-guacara-use"] === "machine_id";
  const plain = fields.filter((each) => !later(each));
  const more = fields.filter(later);
  place.replaceChildren(...plain.flatMap(draw));
  if (more.length) {
    place.append(make("details", {}, make("summary", { textContent: "More settings" }), ...more.flatMap(draw)));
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
