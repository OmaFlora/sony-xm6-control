import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "./styles.css";
import { Xm6ApiClient } from "./api";
import { App } from "./App";
import { AppStore } from "./state/store";
import { ThemeController } from "./theme/theme";

const api = new Xm6ApiClient();
const store = new AppStore(api);
const theme = new ThemeController();

const rootEl = document.getElementById("root");
if (rootEl) {
  createRoot(rootEl).render(
    <StrictMode>
      <App store={store} theme={theme} />
    </StrictMode>
  );
}
