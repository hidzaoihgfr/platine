import { MotionConfig } from "framer-motion";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App, { Safe } from "./App";
import "./styles/global.css";

// Pas de menu du navigateur dans l'application, sauf pour écrire.
addEventListener("contextmenu", (e) => {
  if (!(e.target as HTMLElement).closest("input, textarea")) e.preventDefault();
});

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <Safe>
      <MotionConfig reducedMotion="user">
        <App />
      </MotionConfig>
    </Safe>
  </StrictMode>,
);
