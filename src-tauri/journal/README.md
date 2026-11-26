# Journal resources

`npm run desktop:journal` stages Zentra Journal here before a desktop build: its
standalone server (`server/`) and the Node runtime that runs it (`node/`). Both are
generated and ignored by git. Without them Zentra still builds, and its Journal panel
says the journal is not included.
