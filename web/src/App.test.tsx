import { renderToString } from "react-dom/server";
import { expect, test } from "vitest";
import { App } from "./App";
import { Account, type AccountDeps } from "./auth/account";

test("offers passkey sign-in while it looks for a remembered account", () => {
  const html = renderToString(<App account={new Account({} as AccountDeps)} />);
  expect(html).toContain("Sign in with a passkey");
  expect(html).toContain("disabled");
});
