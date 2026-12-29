// @version 1.0.0
// @default on
// @permissions requests
jisr.plugin({ requests: { "POST /science": () => false, "POST /metrics": () => false, "POST /metrics/v2": () => false } });
