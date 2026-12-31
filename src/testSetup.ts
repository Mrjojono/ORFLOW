import list from "./lib/nodeTypes.fixture.json";
import { setNodeTypes, type NodeType } from "./lib/nodeTypes";

// Node has none. Tests that look at what is kept put their own.
globalThis.localStorage ??= { getItem: () => null, setItem: () => {}, removeItem: () => {} } as unknown as Storage;

// The app asks the engine for them before its first screen.
setNodeTypes(list as NodeType[]);
