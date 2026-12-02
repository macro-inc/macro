// Unicode identifiers and a unicode escape in an identifier (declares alpha).
const café = "latte";
const π = 3.14159;
const \u0061lpha = "escaped name";
const 名前 = `${café} ${π}`;
return [alpha, 名前].join(" ");
