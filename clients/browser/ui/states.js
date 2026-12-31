// What the popup says in place of a list of logins.

const again = { act: "again", label: "Try again" };

const states = {
  no_host: {
    title: "This browser does not know Guácara",
    text: "Run this once on this computer, then try again:",
    code: "guacara native install",
    ...again,
  },
  not_running: {
    title: "Guácara is not running",
    text: "Open the app. If it is open, turn on Settings, Browser extension there.",
    ...again,
  },
  nowhere: {
    title: "No vault yet",
    text: "Add a vault to this browser, or pair it with a Guácara on this computer.",
    act: "settings",
    label: "Set it up",
  },
  unpaired: {
    title: "This browser is not paired",
    text: "Pair it once with the app to fill logins here.",
    act: "settings",
    label: "Pair this browser",
  },
  other_app: {
    title: "The Guácara you paired with is not running",
    text: "Another one is: pair with it as well, or open the first. One that was set up again counts as another.",
    act: "settings",
    label: "Settings",
  },
  locked: {
    title: "Guácara is locked",
    text: "Unlock a vault in the app, then open this again.",
    act: "raise",
    label: "Open Guácara",
  },
};

/** What the person is asked before a login goes to a page or into a vault: the words, and each choice's number. */
export function questionOf(subject) {
  const no = { label: "No", choice: -1 };
  if (subject.ask === "fill") {
    const more = subject.more_hosts ? ` and ${subject.more_hosts} more` : "";
    const saved = subject.saved_for.length ? `It is saved for ${subject.saved_for.join(", ")}${more}.` : "";
    const open = subject.exposed ? " This page is not encrypted: others on the network can read what is filled." : "";
    return {
      title: `Fill ${subject.title} at ${new URL(subject.site).host}?`,
      text: `${saved}${open}`.trim(),
      choices: [{ label: "Fill", choice: 0 }, no],
    };
  }
  if (subject.ask === "save") {
    const named = (login) => [login.title, login.username].filter(Boolean).join(", ");
    return {
      title: `Save the login for ${new URL(subject.site).host}?`,
      text: subject.username ?? "It has no user name.",
      choices: [
        ...subject.vaults.map((vault, choice) => ({ label: `Save as new in ${vault}`, choice })),
        ...subject.updates.map((login, at) => ({
          label: `Change the password of ${named(login)}`,
          choice: subject.vaults.length + at,
        })),
        no,
      ],
    };
  }
  return null;
}

/** The state to draw for an answer about `site` (null for a page that is none), or null when there are logins. */
export function stateOf(site, answer) {
  // This browser's own locked vaults are listed with a way to unlock each.
  if (answer.outcome === "locked" && answer.locked?.length) return null;
  if (Object.hasOwn(states, answer.outcome)) return states[answer.outcome];
  if (answer.outcome !== "done") {
    return { title: "Guácara could not answer", text: answer.why ?? "", ...again };
  }
  if (!site) return { title: "Nothing to fill here", text: "Logins are filled in web pages only." };
  if (answer.logins?.length) return null;
  return {
    title: "No login for this site",
    text: `None of the open vaults has a login saved for ${new URL(site).host}.`,
  };
}
