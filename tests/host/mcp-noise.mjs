// JavaScript that prints where a program's answers go, as it is loaded and when it is called.
console.log("a module that says hello as it loads");
export const noise = (what) => {
  console.log(what);
  console.table([{ in: "a table" }]);
  process.stdout.write("straight to the output\n");
  return "said";
};
