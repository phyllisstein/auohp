import { SassNumber, Value } from "sass";

export function multiply ([a, b]: [Value, Value]) {
    let an = a.assertNumber("a").value;
    let bn = b.assertNumber("b").value;
    return new SassNumber(an * bn);
}

export default {
    "multiply($a, $b)": multiply,
};
