import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { IS_TAURI } from "./api";

// App real (WebView2): o App.css tira o backdrop-filter (ver "APP REAL (WebView2)" la)
if (IS_TAURI) document.documentElement.classList.add("wv2");

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
