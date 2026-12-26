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
  unpaired: {
    title: "This browser is not paired",
    text: "Pair it once with the app to fill logins here.",
    act: "settings",
    label: "Pair this browser",
  },
  other_app: {
    title: "This is not the Guácara you paired with",
    text: "It has another key. If you set the app up again, forget the pairing here and pair once more.",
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

/** The state to draw for an answer about `site` (null for a page that is none), or null when there are logins. */
export function stateOf(site, answer) {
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
