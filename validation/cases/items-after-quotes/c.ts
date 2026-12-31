const a = `${b(`it's`)} "`;
// <tyr-item id="00000006-0000-4000-8000-0000000000e1" type="req">
// After a template in a template
// </tyr-item>
const c = `${d.replace(/[`']/g, "\`")}
// <tyr-item id="made-up" type="req">
`;
// <tyr-item id="00000007-0000-4000-8000-0000000000e1" type="req">
// After a regular expression in a template
// </tyr-item>
