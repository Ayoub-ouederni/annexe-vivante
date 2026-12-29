// What to know before trusting it.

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
          <h2>What it cannot do</h2>
          <p>
            It cannot know whether a number typed by hand is true, or stop a buyer from paying somewhere else.
            If someone loses their key, their own line can no longer change, but everybody is still paid.
            Amounts are public.
          </p>
          <p>It runs on a test network, was not audited, and is not a legal document.</p>
        </section>
        <section>
          <h2>Others worth a look</h2>
          <p>
            <a href="https://github.com/ChrisTu117/cellar">Cellar</a> computes a shared sheet and pays from it
            on Gno.land. <a href="https://github.com/PhiBao/cellproof">Cellproof</a> computes an Excel
            workbook again, off chain, to check its stored results.
          </p>
          <p>
            <a href={REPOSITORY}>Source code, tests and limits</a>
          </p>
        </section>
      </div>
    </footer>
  );
}
