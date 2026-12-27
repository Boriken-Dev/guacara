// The isolated-world script reports field presence, fills fields, or gives the worker a login when asked.
(() => {
  // A page may be asked twice; the second injection changes nothing.
  if (globalThis.guacaraPage) return;

  const NEW = "new-password";
  const value = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value");
  const USER = /user|login|e-?mail|account|usuario|correo|cuenta|identifi/i;
  const CODE = /one.?time|otp|2fa|mfa|two.?factor|verification.?code|auth.*code|c[oó]digo/i;
  const NOT_A_USER =
    /search|busca|captcha|coupon|promo|zip|postal|quantity|amount|first.?name|last.?name|address(?!.*mail)/i;

  /** Every input, those inside open shadow roots too, in document order. */
  function inputs(root, found = []) {
    for (const element of root.querySelectorAll("*")) {
      if (element instanceof HTMLInputElement) found.push(element);
      if (element.shadowRoot) inputs(element.shadowRoot, found);
    }
    return found;
  }

  const parentOf = (element) => element.parentElement ?? element.getRootNode().host ?? null;

  /** Drawn, of a size to type in, and somewhere the page can be scrolled to. */
  function visible(element) {
    const shown = element.checkVisibility({
      opacityProperty: true,
      visibilityProperty: true,
      contentVisibilityAuto: true,
    });
    if (!shown) return false;
    let opacity = 1;
    for (let each = element; each; each = parentOf(each)) opacity *= Number(getComputedStyle(each).opacity);
    if (opacity < 0.2) return false;
    const box = element.getBoundingClientRect();
    if (box.width < 12 || box.height < 8) return false;
    const view = element.ownerDocument.defaultView;
    const page = element.ownerDocument.scrollingElement ?? element.ownerDocument.documentElement;
    const middle = { x: box.x + view.scrollX + box.width / 2, y: box.y + view.scrollY + box.height / 2 };
    return middle.x > 0 && middle.y > 0 && middle.x < page.scrollWidth && middle.y < page.scrollHeight;
  }

  /** Whether a person looking at the page sees this element where it is: nothing lies over its middle. */
  function onTop(element) {
    const box = element.getBoundingClientRect();
    const x = box.x + box.width / 2;
    const y = box.y + box.height / 2;
    let hit = element.ownerDocument.elementFromPoint(x, y);
    while (hit?.shadowRoot && hit !== element) {
      const inner = hit.shadowRoot.elementFromPoint(x, y);
      if (!inner || inner === hit) break;
      hit = inner;
    }
    if (!hit) return false;
    // A label drawn over its own field is part of it.
    return hit === element || hit.closest("label")?.control === element;
  }

  /** This frame and every one around it: of the same origin as this one, and drawn. */
  function frameIsPlain() {
    for (let at = window; at !== at.parent; at = at.parent) {
      let frame;
      try {
        frame = at.frameElement;
      } catch {
        return false;
      }
      if (!frame || !visible(frame)) return false;
    }
    return true;
  }

  const autocomplete = (input) => input.autocomplete.toLowerCase().split(/\s+/);
  const says = (input) =>
    [input.name, input.id, input.placeholder, input.getAttribute("aria-label"), input.labels?.[0]?.textContent]
      .filter(Boolean)
      .join(" ")
      .slice(0, 400);

  const isText = (input) => ["text", "email", "tel", "url"].includes(input.type);
  const isCode = (input) =>
    ["text", "tel", "number", "password"].includes(input.type) &&
    (autocomplete(input).includes("one-time-code") ||
      // One box for each digit is for the person to type into.
      (input.maxLength !== 1 && !autocomplete(input).includes("current-password") && CODE.test(says(input))));

  function usernameIn(group, before) {
    const texts = group.filter(
      (input) => isText(input) && !isCode(input) && input.role !== "searchbox" && !NOT_A_USER.test(says(input)),
    );
    const named = texts.find((input) => autocomplete(input).some((word) => word === "username" || word === "email"));
    const likely = texts.find((input) => input.type === "email" || USER.test(says(input)));
    if (named || likely) return named ?? likely;
    return before ? texts.filter((input) => group.indexOf(input) < group.indexOf(before)).at(-1) : undefined;
  }

  function forms() {
    const groups = new Map();
    for (const input of inputs(document)) {
      if (input.disabled || input.readOnly || !visible(input)) continue;
      const form = input.form ?? "none";
      groups.set(form, [...(groups.get(form) ?? []), input]);
    }
    return groups.values();
  }

  /** The fields of the page's one place to sign in, and whether a place to choose a new password was seen. */
  function find(groups) {
    let choosing = false;
    let best = null;
    for (const group of groups) {
      const code = group.find(isCode);
      const passwords = group.filter((input) => input.type === "password" && input !== code);
      const current = passwords.filter((input) => autocomplete(input).includes("current-password"));
      const fresh = passwords.some((input) => autocomplete(input).includes(NEW));
      // Two passwords to type, or one that is marked new, is a form that chooses a password. Only a field that says it
      // takes the present one is filled there.
      const chooses = fresh || passwords.length > 1;
      choosing ||= chooses;
      const password = current.length === 1 ? current[0] : chooses ? undefined : passwords[0];
      const username = chooses ? undefined : usernameIn(group, password);
      if (!password && !username && !code) continue;
      const found = { username, password, code };
      const score =
        (password ? 4 : 0) + (code ? 2 : 0) + (username ? 1 : 0) + (group.includes(document.activeElement) ? 8 : 0);
      if (!best || score > best.score) best = { found, score };
    }
    return { found: best?.found ?? {}, choosing };
  }

  function forSaving(groups) {
    let best;
    for (const group of groups) {
      const passwords = group.filter((input) => input.type === "password" && !isCode(input) && value.get.call(input));
      // Where a form holds an old and a new password and says neither, the new one comes after.
      const password = passwords.find((input) => autocomplete(input).includes(NEW)) ?? passwords.at(-1);
      if (!password) continue;
      const found = { password, username: usernameIn(group, password) };
      if (group.includes(document.activeElement)) return found;
      best ??= found;
    }
    return best;
  }

  /** Writes as a person's typing would leave it, past a framework's own watch on the field. */
  function write(input, text) {
    input.focus({ preventScroll: true });
    value.set.call(input, text);
    input.dispatchEvent(new InputEvent("input", { bubbles: true, composed: true, inputType: "insertReplacementText" }));
    input.dispatchEvent(new Event("change", { bubbles: true }));
  }

  globalThis.guacaraPage = {
    /** The frame's own origin and the names of the fields that can be filled. */
    look() {
      if (!frameIsPlain()) return { origin: self.origin, has: [], choosing: false, typed: false };
      const groups = [...forms()];
      const { found, choosing } = find(groups);
      const has = Object.keys(found).filter((name) => found[name]);
      return { origin: self.origin, has, choosing, typed: !!forSaving(groups) };
    },

    /** Gives the worker the values of the form in the frame it chose. */
    save(origin) {
      if (self.origin !== origin || !frameIsPlain()) return null;
      const found = forSaving(forms());
      if (!found) return null;
      return {
        username: found.username ? value.get.call(found.username) || null : null,
        password: value.get.call(found.password),
      };
    },

    /** Fills `values` by name into the fields found now, in a page that is still of `origin`; says which it filled. */
    fill(origin, values) {
      if (self.origin !== origin || !frameIsPlain()) return { filled: [], covered: false };
      const { found } = find(forms());
      const filled = [];
      let covered = false;
      for (const name of ["username", "password", "code"]) {
        const input = found[name];
        if (!input || typeof values[name] !== "string") continue;
        if (!onTop(input)) input.scrollIntoView({ block: "center", inline: "nearest", behavior: "instant" });
        // Something lies over it: the person does not see what would be filled.
        if (!onTop(input) || !visible(input)) {
          covered = true;
          continue;
        }
        write(input, values[name]);
        filled.push(name);
      }
      return { filled, covered };
    },
  };
})();
