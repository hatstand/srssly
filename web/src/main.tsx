import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import { Account } from "./auth/account";
import "./styles.css";

const root = document.getElementById("root");
if (!root) throw new Error("index.html is missing #root");
createRoot(root).render(
  <StrictMode>
    <App account={new Account()} />
  </StrictMode>,
);
