Write a class for a bank account.

```cairn
Account(string owner)                       // the constructor
string Owner                                // a property
int Balance                                 // a property; a new account has 0
bool Deposit(int amount)
Result<int, string> Withdraw(int amount)
```

`Deposit` adds `amount` to the balance and returns `true`; when `amount` is 0 or less it
changes nothing and returns `false`. `Withdraw` takes `amount` off and returns the new
balance; when `amount` is 0 or less, or more than the balance, it changes nothing and
returns an `Err` (with any message).
