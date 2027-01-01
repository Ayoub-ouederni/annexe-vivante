// How it works, and why it can be trusted.

const REPOSITORY = 'https://github.com/Ayoub-ouederni/annexe-vivante';

export function About() {
  return (
    <footer class="about">
      <div class="columns">
        <section>
          <h2>How it works</h2>
          <p>
            The contract unpacks the .xlsx file, reads its cells and runs its formulas, all inside one
            transaction. It keeps the file, the signatures and what each person was paid. It has no
            administrator, and its code cannot be replaced.
          </p>
          <p>
            Its engine finds the same results as LibreOffice on 7,920 random formulas, and answers by name to
            16,000 damaged files: both are in its tests. This page runs the same code.
          </p>
        </section>
        <section>
          <h2>Nobody has to be believed</h2>
          <p>
            The file is public, so anyone can run its formulas again and check each payment. The sheet is
            shown as the contract reads it. If someone loses their key, everybody else is still paid.
          </p>
          <p>Runs on the Stellar test network, with demonstration money.</p>
        </section>
        <section>
          <h2>Others worth a look</h2>
          <p>
            <a href="https://github.com/ChrisTu117/cellar">Cellar</a> computes a shared sheet and pays from it
            on Gno.land. <a href="https://github.com/PhiBao/cellproof">Cellproof</a> computes an Excel
            workbook again, off chain, to check its stored results.
          </p>
          <p>
            <a href={REPOSITORY}>Source code and tests</a>
          </p>
        </section>
      </div>
    </footer>
  );
}
