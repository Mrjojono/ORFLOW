import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import ErrorBoundary from "./components/ErrorBoundary";
import DialogHost from "./components/modals/DialogHost";
import { loadNodeTypes } from "./lib/nodeTypes";
import { logError } from "./lib/errorReporter";
import "./styles/globals.css";

const show = () => ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <ErrorBoundary>
      <App />
    </ErrorBoundary>
    <DialogHost />
  </React.StrictMode>,
);

loadNodeTypes()
  .catch((e) => logError(`The kinds of steps could not be loaded: ${e}`, "Startup"))
  .finally(show);
