import list from "./lib/nodeTypes.fixture.json";
import { setNodeTypes, type NodeType } from "./lib/nodeTypes";

// The app asks the engine for them before its first screen.
setNodeTypes(list as NodeType[]);
