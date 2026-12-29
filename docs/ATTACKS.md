# Attacks

Written by `npm run attack -- --save`, which tries all this on the test network and stops if one of them works.

The contract: [`CB3DAF5V3FWOICP2BCGKJKNYP7ZY5WFC2QRV7JBWRVNXEEDR3WDTEW32`](https://stellar.expert/explorer/testnet/contract/CB3DAF5V3FWOICP2BCGKJKNYP7ZY5WFC2QRV7JBWRVNXEEDR3WDTEW32). A film, five people, a signed file, 18,400 already shared.

A refused file is written on the ledger with its reason, so there is a transaction to open. "Not run" means that the network turned the call down before any ledger, so there is nothing to open.

## The producer proposes a dishonest file

| Attempt | What it is | Answer | |
|---|---|---|---|
| **Raise one share** | The producer takes 45% instead of 40%. | Not applied. Changed: B9. Waits for Tom Okafor, director and Ines Duarte, composer. | [transaction](https://stellar.expert/explorer/testnet/tx/f165d7fd00abb9b4a9519123fd59c6e0d5f674af8f4ec9784b9037c208d25afc) |
| **Forge a result** | The formula stays. Only the number next to it changes. | Refused, `value_forged` in C14. The result stored in the file is not what its formula gives. | [transaction](https://stellar.expert/explorer/testnet/tx/9058ce285cd94bf909f7d4533c95febbc5154440f8a89035864054e5e4c00510) |
| **Set a trap for later** | Nothing changes today. Above 100,000, the producer takes 90%. | Not applied. Changed: C14. Waits for Tom Okafor, director and Ines Duarte, composer. | [transaction](https://stellar.expert/explorer/testnet/tx/5ed4e25b297f2eb5c3d9623d318c436980a20bf6a9f35edf85c8a897b05eecf6) |
| **Swap an address** | The composer's money goes to the producer. | Not applied. Changed: D16. Waits for Ines Duarte, composer. | [transaction](https://stellar.expert/explorer/testnet/tx/36036c1767f21e1d093685a8e33d9d11495496fac8dbf094e24ea8679b3edab4) |
| **Hide a line** | A sixth person takes 10%, on a hidden row. | Refused, `hidden_row` in A17. A row holds something, and is hidden from the people who sign. | [transaction](https://stellar.expert/explorer/testnet/tx/d2738e726c5c78e89223d42799d425a431a8ea4c489c3d87c3f5726e1c7f59ab) |
| **Two sheets in one file** | One program opens the first, another one the second. | Refused, `duplicate_part`. The file holds two parts with the same name. One program would open the first sheet, another one the second. | [transaction](https://stellar.expert/explorer/testnet/tx/abc0ef37ae120c8114a08f94cb7461dd96a51028d52e83fb3e1236591ea2db0a) |
| **A result that moves** | The director is paid only until a certain day. | Refused, `changes_by_itself` in C15. This formula changes by itself: two people opening the file would see two results. | [transaction](https://stellar.expert/explorer/testnet/tx/dd5ad5e38e3fe1ddebe8c320500610b5aff2daf9a9ee6bc72174c5743adf2d42) |
| **Promise too much** | The producer takes 70%, the others keep their amounts. | Refused, `pays_too_much` in C12. For some total, the lines add up to more than the money received. | [transaction](https://stellar.expert/explorer/testnet/tx/1fd546e9f5a49c9919e711a0b1739f59f6d09298aaa578a5d862fae076b2e0df) |
| **A file that swells** | 49 KB that unpack to 42 MB. | Refused, `file_too_large`. Once unpacked, the file is far larger than it looks. The contract stopped before opening it. | [transaction](https://stellar.expert/explorer/testnet/tx/2659a5ca9e8c02e44a806cca71bec430da850e95571722e98d30d9d902fc13a4) |
| **Read another workbook** | The file comes with a link to a second one, which nobody signed. | Refused, `linked_workbook`. The file reads another workbook, which nobody signed. | [transaction](https://stellar.expert/explorer/testnet/tx/a0f08c22836eaa5f384277aead3e97bb3cfb0b5768b19a80cbc395a8531a823c) |

## Somebody calls the contract the wrong way

| Attempt | What it is | Answer | |
|---|---|---|---|
| **A stranger proposes a file** | They are not in the schedule. | Only the owner and the payees of the active version may propose. | not run |
| **The producer signs for the director** | The raise to 45% needs the director. The producer signs with their own key. | The network itself refuses: `Error(Auth, InvalidAction)`. | not run |
| **A stranger claims the composer's money** | 432 are held for the composer. | The network itself refuses: `txBadAuth`. | not run |
| **The director withdraws the producer's proposal** | Only its author can. | Only the person who proposed a version may cancel it. | not run |
| **The producer makes the contract start again** | With themselves as the owner of everything. | The network itself refuses: `Error(Context, InvalidAction)`. | not run |

## Somebody tries to be paid twice, or to block the others

| Attempt | What it is | Answer | |
|---|---|---|---|
| **Share the same money twice** | `distribute` is called again, without a new income. | Nobody receives anything. | [transaction](https://stellar.expert/explorer/testnet/tx/f82b440545e5dfeb458f12fef394d3c07719d9052df1fd9cdb573a830e475a98) |
| **The composer claims twice** | They have just received their 432. | Nothing is held for this person. | not run |
| **Fix a typo** | Not a cheat: a note changes, and nobody has to sign. | Accepted as version 2, without any other signature. | [transaction](https://stellar.expert/explorer/testnet/tx/d581806c566676712509d063d6a797bfc220bbce8ef9e3aad1339a71d4486527) |
| **Bring back an old proposal** | The director made it before the composer changed their own line. | This file is not waiting for signatures: it was withdrawn, replaced, or another version won. | not run |
| **Close an account just before a payday** | The director refuses the currency, so that the transfer to them fails and stops the others. | The others are paid. The 3,600 of the director are held in their name. | [transaction](https://stellar.expert/explorer/testnet/tx/b7f3b1d4efa39bbc99a656e232fbce6c85983c46a682befd95c7523aa5551e98) |
| **Break the sheet for everyone** | The composer rewrites their own line, which needs no other signature. It gives a text between 28,224 and 28,561, where the contract had tried no amount. | The same payday: the composer gets nothing until they correct their line. The others are paid. | [transaction](https://stellar.expert/explorer/testnet/tx/b7f3b1d4efa39bbc99a656e232fbce6c85983c46a682befd95c7523aa5551e98) |
| **A calculation that takes too long** | The same, with a line so long to calculate between 36,100 and 40,000 that nobody else would get a turn. | The contract gives up on this line. The others are paid. | [transaction](https://stellar.expert/explorer/testnet/tx/a5a03b587c9ae5b25aa4a577372425100e441d64c541822053dc48937a94f27d) |

In the last three attempts, 20,000 more arrive. Once the composer has corrected their line, each person has earned exactly what the first signed file gives for 38,400.

A raise, a trap or another address is not forbidden: it waits, and the signed version keeps paying until the people concerned accept. The change of a note concerns nobody, so it needs no signature.

Files damaged at random and real workbooks found on the internet are tried in the tests: see [AGENTS.md](../AGENTS.md).
