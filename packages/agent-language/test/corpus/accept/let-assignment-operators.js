// Every assignment and update operator, on let bindings only.
let n = 1;
n = 2;
n += 3;
n -= 1;
n *= 4;
n /= 2;
n %= 5;
n++;
n--;
++n;
--n;
let s = null;
s ??= "fallback";
let flag = false;
flag ||= true;
flag &&= n > 0;
return { n, s, flag };
