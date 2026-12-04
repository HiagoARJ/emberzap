import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "./styles.css";
import { loadEmojiFont } from "./lib/emojiFont";
// Antes do App: a store de tema já escreve `data-theme` no <html> e o 1º quadro sai certo.
import "./stores/theme";
import App from "./App";

void loadEmojiFont(document.fonts);

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
