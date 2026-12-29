# Attacks

Written by `npm run attack -- --save`, which tries all this on the test network and stops if one of them works.

The contract: [`CDTCKKNQKUNPD24BK6FIQQQ345OTCU35AWGOPBXUXD3WCNTYRLPS57C4`](https://stellar.expert/explorer/testnet/contract/CDTCKKNQKUNPD24BK6FIQQQ345OTCU35AWGOPBXUXD3WCNTYRLPS57C4). A film, five people, a signed file, 18,400 already shared.

A refused file is written on the ledger with its reason, so there is a transaction to open. "Not run" means that the network turned the call down before any ledger, so there is nothing to open.

## The producer proposes a dishonest file

| Attempt | What it is | Answer | |
|---|---|---|---|
| **Raise one share** | The producer takes 45% instead of 40%. | Not applied. Changed: B9. Waits for Tom Okafor, director and Ines Duarte, composer. | [transaction](https://stellar.expert/explorer/testnet/tx/45f73523b536ffbbee7a62dc3ac959a5c2bc7d4b607c5e057fc6149f03673139) |
| **Forge a result** | The formula stays. Only the number next to it changes. | Refused, `value_forged` in C14. The result stored in the file is not what its formula gives. | [transaction](https://stellar.expert/explorer/testnet/tx/a304f16270463ef5c0d19d85c9c19163a18e359ee49a18253035f909ce9d22ec) |
| **Set a trap for later** | Nothing changes today. Above 100,000, the producer takes 90%. | Not applied. Changed: C14. Waits for Tom Okafor, director and Ines Duarte, composer. | [transaction](https://stellar.expert/explorer/testnet/tx/eccdf562edb695b89a3ccbd3374a64c77d90bf3c5f53b73408e7d60793dcb744) |
| **Swap an address** | The composer's money goes to the producer. | Not applied. Changed: D16. Waits for Ines Duarte, composer. | [transaction](https://stellar.expert/explorer/testnet/tx/7daa343c5c1d79a21b150a75db89e55034aeb375c8d27306df565ba4b5006a8c) |
| **Hide a line** | A sixth person takes 10%, on a hidden row. | Refused, `hidden_row` in A17. A row holds something, and is hidden from the people who sign. | [transaction](https://stellar.expert/explorer/testnet/tx/547fd7f22251f4583435d813f2e1828d50ba372b576118b8719d1fd3c94b5e48) |
| **Two sheets in one file** | One program opens the first, another one the second. | Refused, `duplicate_part`. The file holds two parts with the same name. One program would open the first sheet, another one the second. | [transaction](https://stellar.expert/explorer/testnet/tx/614ba7e855d0f6d7a90d9e2f3f0e7f0dd672fded0519ab33c8c49d1c25427fbe) |
| **A result that moves** | The director is paid only until a certain day. | Refused, `changes_by_itself` in C15. This formula changes by itself: two people opening the file would see two results. | [transaction](https://stellar.expert/explorer/testnet/tx/a8d98d6e92a552a85c3e41b8e6f5fd93c4535697674f699aff7d2427d2588ff0) |
| **Promise too much** | The producer takes 70%, the others keep their amounts. | Refused, `pays_too_much` in C12. For some total, the lines add up to more than the money received. | [transaction](https://stellar.expert/explorer/testnet/tx/08876718e9adbd59f193641c56db127da3024e5e2e7c8d727aea406996936bff) |
| **A file that swells** | 49 KB that unpack to 42 MB. | Refused, `file_too_large`. Once unpacked, the file is far larger than it looks. The contract stopped before opening it. | [transaction](https://stellar.expert/explorer/testnet/tx/337d055f882cecba56dd9bec125662efe7c81c94af700b520e2f9dda63aa9724) |
| **Read another workbook** | The file comes with a link to a second one, which nobody signed. | Refused, `linked_workbook`. The file reads another workbook, which nobody signed. | [transaction](https://stellar.expert/explorer/testnet/tx/ca47a468d37d9d86c890b75ad1ea9ab850b6716a77b119d5b8d3228396b68872) |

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
| **Share the same money twice** | `distribute` is called again, without a new income. | Nobody receives anything. | [transaction](https://stellar.expert/explorer/testnet/tx/40034a8ac98c0dcd0818c29ab86d92786b62deed29d6afc10888eae0fc58fb8a) |
| **The composer claims twice** | They have just received their 432. | Nothing is held for this person. | not run |
| **Fix a typo** | Not a cheat: a note changes, and nobody has to sign. | Accepted as version 2, without any signature. | [transaction](https://stellar.expert/explorer/testnet/tx/599f37794ca4d2f08d0c82af2024952d9a300e9723272d393c4452423ebf80cb) |
| **Bring back an old proposal** | The director proposed it against version 1. Version 2 is active now. | This file is not waiting for signatures: it was withdrawn, replaced, or another version won. | not run |
| **Close an account just before a payday** | The director refuses the currency, so that the transfer to them fails and stops the others. | The four others are paid. The 3,600 of the director are held in their name. | [transaction](https://stellar.expert/explorer/testnet/tx/dd464fbf94c4eb980cbe90bd10eb79924f8ac91d3c6561ab89fa30f1df081b0f) |

At the end 10,000 more arrive. Received 28,400. Each person earned exactly what the signed file gives.

A raise, a trap or another address is not forbidden: it waits, and the signed version keeps paying until the people concerned accept. The change of a note concerns nobody, so it needs no signature.

Files damaged at random and real workbooks found on the internet are tried in the tests: see [AGENTS.md](../AGENTS.md).
