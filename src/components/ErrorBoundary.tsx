import { Component, type ReactNode } from "react";
import { useErrorLogStore } from "../stores/errorLogStore";
import { Button } from "./ui/button";

interface Props {
  children: ReactNode;
  fallback?: ReactNode;
}

interface State {
  error: Error | null;
}

export default class ErrorBoundary extends Component<Props, State> {
  state: State = { error: null };

  static getDerivedStateFromError(error: Error) {
    return { error };
  }

  componentDidCatch(error: Error, info: React.ErrorInfo) {
    console.error("[ErrorBoundary]", error, info.componentStack);
    useErrorLogStore
      .getState()
      .addError("ERROR", `React render error: ${error.message}`);
  }

  render() {
    if (this.state.error) {
      return (
        this.props.fallback ?? (
          <div className="flex flex-col items-center justify-center gap-3 p-6 text-center">
            <p className="text-sm font-medium text-danger">Something went wrong</p>
            <pre className="max-w-full overflow-auto rounded-md border border-border bg-background p-3 text-left text-xs text-muted">
              {this.state.error.message}
            </pre>
            <Button onClick={() => this.setState({ error: null })}>Try again</Button>
          </div>
        )
      );
    }
    return this.props.children;
  }
}
