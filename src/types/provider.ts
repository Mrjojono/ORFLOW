/** A service that gives models. Mirrors `View` in `core/src/providers/mod.rs`. */
export interface Provider {
  id: string;
  name: string;
  /** `null`: the Claude API. */
  address: string | null;
  has_key: boolean;
  /** Its key is sent without being encrypted. */
  exposed: boolean;
  on: boolean;
  /** As last listed by the service. */
  models: string[];
}

export interface ProviderDraft {
  /** Without one: a new service. */
  id?: string;
  name: string;
  address: string;
  /** Without one: as it is. Empty: no key any more. */
  key?: string;
}

/** A program that does the work of AI steps. */
export interface Runtime {
  id: string;
  name: string;
  program: string;
  how_to_install: string;
  how_to_sign_in: string;
  on: boolean;
}

export interface RuntimeFound {
  path: string;
  version: string;
  signed_in: "yes" | "no" | "unknown";
}
