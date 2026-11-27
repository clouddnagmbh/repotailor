namespace acme.bookshop;

@title: 'Books'
entity Books : managed, cuid {
    title : String(111)   @mandatory;   // the title
    stock : Integer;
}
