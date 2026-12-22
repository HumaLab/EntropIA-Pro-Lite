/**
 * The 3D renderer library. Its chunk is large and only the graph tab draws
 * with it, so it loads on demand; the analysis panel may start it early.
 */
export const loadGraphRenderer = () => import('3d-force-graph')
